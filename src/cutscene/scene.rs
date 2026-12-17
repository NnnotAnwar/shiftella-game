//! The standalone stage for cutscenes: Café Nocturne (`map::CAFE_LAYOUT`) with the rainy
//! street, platform and tracks behind it. Lamps can be switched off (the dark café of the
//! opening) and back on one by one; trains pass with the light sweep.
//!
//! The integration can use it as-is, or draw the live game world with the player's camera
//! ([`super::CutscenePlayer::world_camera`]) and actors instead.

use macroquad::prelude::*;

use crate::camera::WorldCamera;
use crate::map::{CAFE_LAYOUT, Map, TILE, Tile};
use crate::render::colors as pal;
use crate::render::draw::{alpha, mix, radial, rect_v, rrect_v, soft_shadow};
use crate::render::*;

use super::actors::Actor;

/// World size the default (zoom 1.0) camera fits on screen: café + a strip of street.
pub const OVERVIEW_SIZE: Vec2 = Vec2::new(32.0 * TILE, 21.6 * TILE);
/// World point of the overview camera.
pub const OVERVIEW_CENTER: Vec2 = Vec2::new(15.0 * TILE, 5.4 * TILE);

struct Piece {
    sprite: &'static str,
    origin: Vec2,
    size: (u8, u8),
    facing: Facing,
    dirty: f32,
}

impl Piece {
    fn at(sprite: &'static str, x: f32, y: f32, size: (u8, u8)) -> Piece {
        Piece {
            sprite,
            origin: vec2(x, y) * TILE,
            size,
            facing: Facing::Down,
            dirty: 0.0,
        }
    }
    fn facing(mut self, f: Facing) -> Piece {
        self.facing = f;
        self
    }
    fn is_lamp(&self) -> bool {
        is_lamp_sprite(self.sprite)
    }
}

/// Furniture that goes dark with the closed café and lights up in the opening cascade.
pub fn is_lamp_sprite(sprite: &str) -> bool {
    matches!(
        sprite,
        "floor_lamp"
            | "pendant_lamp"
            | "jukebox"
            | "menu_holo_board"
            | "register"
            | "coffee_machine"
            | "radio"
            | "stove"
            | "oven"
            | "fridge"
            | "candle"
            | "table_round_2"
            | "table_square_4"
    )
}

/// Grandma's lamp in the window on the stage (`map::CAFE_LAYOUT`): the floor lamp under the
/// first window, like `sim::grid::DEFAULT_LAYOUT`'s `l` (its top-left, world px). The opening's
/// cascade starts there; the live café hands its own lamp in with [`CafeScene::set_window_lamp`].
pub const WINDOW_LAMP: Vec2 = Vec2::new(6.0 * TILE, 1.0 * TILE);

/// The café + street stage.
pub struct CafeScene {
    pub map: Map,
    furniture: Vec<Piece>,
    /// Per furniture piece: brightness 0..1 (only lamps use it).
    lamp: Vec<f32>,
    /// Per furniture piece: when it switches on during a cascade (0..1), `None` = not a lamp.
    lamp_order: Vec<Option<f32>>,
    /// Target: 1 = every lamp on, 0 = dark café.
    lights_target: f32,
    /// Cascade progress 0..1 (`None` = lamps follow `lights_target` directly).
    cascade: Option<(f32, f32)>,
    /// The cascade switches lamps off (farthest first, the window lamp last).
    cascade_off: bool,
    /// GPU resources, created on the first draw (keeps the logic usable without a window).
    statics: Option<StaticLayer>,
    low_walls: Vec<(Vec2, WallMask, WallKind)>,
    glass: Vec<Rect>,
    lighting: Option<Lighting>,
    pub street: Rect,
    street_lights: Vec<Light>,
    pub weather: Weather,
    /// Train progress 0..1 (right → left), `None` = no train.
    pub train: Option<f32>,
    /// Distance of the farthest lamp from the cascade start (normalises `lamp_at`).
    cascade_max_d: f32,
    /// Lida's lamp in the window (top-left, world px): the cascade starts there, and it can be
    /// lit on its own (the opening, the storm) — see [`CafeScene::window_lamp`].
    window_lamp: Vec2,
    /// The window lamp's own brightness while it is lit or put out on its own (`None` = it
    /// follows the other lamps), and where it is going.
    window_k: Option<f32>,
    window_target: f32,
    /// The lamps go out but the window lamp stays lit (the storm).
    keep_window: bool,
    /// 0..1 — the station, the street lamps and the signs are dark (the storm's blackout).
    city_dark: f32,
    city_target: f32,
    /// The façade as the scene stages it: `Some(true)` the franchise's sign and promo screen,
    /// `Some(false)` the café's own; `None` = as the café is.
    pub sold: Option<bool>,
    /// The middle of the door in the back wall (world x), where the sign hangs; `None`:
    /// the door is in the front wall and the sign stands on its post on the street.
    wall_sign_x: Option<f32>,
    /// Grandma's lamp was taken out of the window (the sale's last morning): not drawn.
    pub window_lamp_gone: bool,
    /// 0..1 how "lived-in night" the café looks (ambient when lit).
    pub night_progress: f32,
}

impl Default for CafeScene {
    fn default() -> Self {
        Self::new()
    }
}

impl CafeScene {
    pub fn new() -> CafeScene {
        let map = Map::from_layout(CAFE_LAYOUT);
        let furniture = build_furniture(&map);
        let mut glass = Vec::new();
        for y in 0..map.height {
            for x in 0..map.width {
                if map.get(x, y) == Some(Tile::Window) {
                    glass.push(window_glass_rect(vec2(x as f32, y as f32)));
                }
            }
        }
        let street = Rect::new(
            -8.0 * TILE,
            -10.0 * TILE,
            (map.width as f32 + 16.0) * TILE,
            8.55 * TILE,
        );
        let mut scene = CafeScene {
            lamp: vec![1.0; furniture.len()],
            lamp_order: vec![None; furniture.len()],
            lights_target: 1.0,
            cascade: None,
            cascade_off: false,
            map,
            furniture,
            statics: None,
            low_walls: Vec::new(),
            glass,
            lighting: None,
            street_lights: outside_lights(street),
            street,
            weather: Weather::default(),
            train: None,
            night_progress: 0.15,
            cascade_max_d: 1.0,
            window_lamp: WINDOW_LAMP,
            window_k: None,
            window_target: 1.0,
            keep_window: false,
            city_dark: 0.0,
            city_target: 0.0,
            sold: None,
            wall_sign_x: None,
            window_lamp_gone: false,
        };
        scene.order_lamps();
        scene
    }

    /// The cascade order: the lamp in the window first, then outward.
    fn order_lamps(&mut self) {
        let first = self.window_lamp;
        let lamps: Vec<(usize, f32)> = self
            .furniture
            .iter()
            .enumerate()
            .filter(|(_, p)| p.is_lamp())
            .map(|(i, p)| (i, p.origin.distance(first)))
            .collect();
        let max_d = lamps.iter().map(|l| l.1).fold(1.0, f32::max);
        for (i, d) in lamps {
            self.lamp_order[i] = Some(if d < TILE {
                0.0
            } else {
                0.18 + 0.82 * d / max_d
            });
        }
        self.cascade_max_d = max_d;
    }

    /// Where grandma's lamp in the window stands (top-left, world px): the live café's own
    /// window lamp (`sim::World::window_light`), else the stage's [`WINDOW_LAMP`].
    pub fn set_window_lamp(&mut self, origin: Option<Vec2>) {
        self.window_lamp = origin.unwrap_or(WINDOW_LAMP);
        self.order_lamps();
    }

    /// Lida's lamp in the window (top-left, world px).
    pub fn window_lamp(&self) -> Vec2 {
        self.window_lamp
    }

    /// The window lamp is the piece at `origin` (top-left, world px).
    pub fn is_window_lamp(&self, origin: Vec2) -> bool {
        origin.distance(self.window_lamp) < 0.5 * TILE
    }

    /// Switches the window lamp alone on or off (a short warm flicker), the other lamps
    /// staying as they are: the opening's first lamp, the one lamp left in the storm.
    pub fn window_lamp_on(&mut self, on: bool) {
        let now = self.lamp_at(self.window_lamp);
        self.window_k = Some(now);
        self.window_target = if on { 1.0 } else { 0.0 };
    }

    /// The scene switches the window lamp itself right now (lit or put out on its own): it
    /// shows as the scene has it, whatever the café's switch says.
    pub fn window_staged(&self) -> bool {
        self.window_k.is_some()
    }

    /// Brightness 0..1 of the window lamp right now.
    pub fn window_level(&self) -> f32 {
        self.lamp_at(self.window_lamp)
    }

    /// The station, the street lamps and the signs go dark (`true`, over a second) or come
    /// back.
    pub fn set_city_dark(&mut self, dark: bool) {
        self.city_target = if dark { 1.0 } else { 0.0 };
    }

    /// The town lit, the façade as the café is (a new scene).
    pub fn reset_outside(&mut self) {
        self.city_dark = 0.0;
        self.city_target = 0.0;
        self.sold = None;
        self.window_lamp_gone = false;
    }

    /// 0..1 how dark the town outside is.
    pub fn city_dark(&self) -> f32 {
        self.city_dark
    }

    /// All lamps on (`true`) or the dark, closed café (`false`), immediately.
    pub fn set_lights(&mut self, on: bool) {
        self.lights_target = if on { 1.0 } else { 0.0 };
        self.cascade = None;
        self.cascade_off = false;
        self.window_k = None;
        self.keep_window = false;
        for (i, l) in self.lamp.iter_mut().enumerate() {
            if self.lamp_order[i].is_some() {
                *l = self.lights_target;
            }
        }
    }

    /// Switch the lamps on one by one over `seconds` (window lamp first).
    pub fn lights_cascade(&mut self, seconds: f32) {
        self.lights_target = 1.0;
        self.cascade = Some((0.0, seconds.max(0.1)));
        self.cascade_off = false;
        // a window lamp lit on its own stays lit (it was the first one)
        if self.window_k.is_some() {
            self.window_target = 1.0;
        }
    }

    /// Switch the lamps off one by one over `seconds` (the window lamp last) — closing time.
    pub fn lights_out(&mut self, seconds: f32) {
        self.lights_target = 0.0;
        self.cascade = Some((0.0, seconds.max(0.1)));
        self.cascade_off = true;
        self.keep_window = false;
        // a window lamp the scene lit itself goes out with the rest — the last one
    }

    /// Like [`CafeScene::lights_out`], but grandma's lamp in the window stays on: the storm
    /// (its battery is older than Karolina).
    pub fn lights_out_but_window(&mut self, seconds: f32) {
        let now = self.window_level();
        self.lights_out(seconds);
        self.window_k = Some(now);
        self.window_target = 1.0;
        self.keep_window = true;
    }

    /// Brightness 0..1 of a lamp standing at `origin` (world px). Lets the live café follow
    /// the stage lights: dark in the opening, then lit one by one from the window outward.
    pub fn lamp_at(&self, origin: Vec2) -> f32 {
        if let Some(k) = self.window_k
            && self.is_window_lamp(origin)
        {
            return match self.cascade {
                // closing time: it goes out last, with the cascade
                Some((p, dur)) if self.cascade_off && !self.keep_window => {
                    k.min(1.0 - ((p - 1.0) * dur / 0.35).clamp(0.0, 1.0))
                }
                _ => k,
            };
        }
        match self.cascade {
            Some((p, dur)) => {
                let d = origin.distance(self.window_lamp);
                let at = if d < TILE {
                    0.0
                } else {
                    0.18 + 0.82 * (d / self.cascade_max_d).min(1.0)
                };
                if self.cascade_off {
                    1.0 - ((p - (1.0 - at)) * dur / 0.35).clamp(0.0, 1.0)
                } else {
                    ((p - at) * dur / 0.35).clamp(0.0, 1.0)
                }
            }
            None => self.light_level(),
        }
    }

    pub fn cascade_done(&self) -> bool {
        self.cascade.is_none()
    }

    /// Overall light level 0..1 (average lamp brightness).
    pub fn light_level(&self) -> f32 {
        let (mut sum, mut n) = (0.0, 0.0);
        for (i, l) in self.lamp.iter().enumerate() {
            if self.lamp_order[i].is_some() {
                sum += *l;
                n += 1.0;
            }
        }
        if n > 0.0 { sum / n } else { 1.0 }
    }

    pub fn update(&mut self, dt: f32) {
        if let Some(k) = &mut self.window_k {
            let step = dt / 0.35;
            *k = if *k < self.window_target {
                (*k + step).min(self.window_target)
            } else {
                (*k - step).max(self.window_target)
            };
        }
        let step = dt / 1.2;
        self.city_dark = if self.city_dark < self.city_target {
            (self.city_dark + step).min(self.city_target)
        } else {
            (self.city_dark - step).max(self.city_target)
        };
        if let Some((p, dur)) = &mut self.cascade
            && self.cascade_off
        {
            *p += dt / *dur;
            let p = *p;
            for (i, l) in self.lamp.iter_mut().enumerate() {
                if let Some(at) = self.lamp_order[i]
                    && p >= 1.0 - at
                {
                    *l = (*l - dt / 0.35).max(0.0);
                }
            }
            let order = &self.lamp_order;
            let dark = self
                .lamp
                .iter()
                .enumerate()
                .all(|(i, l)| order[i].is_none() || *l <= 0.0);
            if p >= 1.0 && dark {
                self.cascade = None;
                self.cascade_off = false;
                if !self.keep_window
                    && let Some(k) = &mut self.window_k
                {
                    *k = 0.0;
                    self.window_target = 0.0;
                }
            }
        } else if let Some((p, dur)) = &mut self.cascade {
            *p += dt / *dur;
            let p = *p;
            for (i, l) in self.lamp.iter_mut().enumerate() {
                if let Some(at) = self.lamp_order[i]
                    && p >= at
                {
                    *l = (*l + dt / 0.35).min(1.0);
                }
            }
            if p >= 1.0 && self.lamp.iter().all(|l| *l >= 1.0) {
                self.cascade = None;
            }
        } else {
            for (i, l) in self.lamp.iter_mut().enumerate() {
                if self.lamp_order[i].is_some() {
                    let step = dt / 0.4;
                    *l = if *l < self.lights_target {
                        (*l + step).min(self.lights_target)
                    } else {
                        (*l - step).max(self.lights_target)
                    };
                }
            }
        }
    }

    /// The camera for `center` (world px) and `zoom` (1.0 = overview zoom).
    pub fn camera(&self, center: Vec2, zoom: f32) -> Camera2D {
        let screen = Rect::new(0.0, 0.0, screen_width(), screen_height());
        let mut cam = WorldCamera::fit(OVERVIEW_SIZE, screen);
        cam.zoom *= zoom;
        // keep the view on the stage (no black void beside the café)
        let half = vec2(screen.w, screen.h) / cam.zoom / 2.0;
        let b = self.bounds();
        let clamp = |c: f32, lo: f32, hi: f32, h: f32| {
            if hi - lo <= 2.0 * h {
                (lo + hi) / 2.0
            } else {
                c.clamp(lo + h, hi - h)
            }
        };
        cam.center = vec2(
            clamp(center.x, b.x, b.x + b.w, half.x),
            clamp(center.y, b.y, b.y + b.h, half.y),
        );
        cam.to_camera2d()
    }

    /// World area worth looking at: the café and the street strip above it.
    pub fn bounds(&self) -> Rect {
        let ms = self.map.size_px();
        Rect::new(
            -0.5 * TILE,
            self.street.y + 1.5 * TILE,
            ms.x + TILE,
            // extra floor below the café: room under the dialogue box when framing low actors
            ms.y + 3.5 * TILE - (self.street.y + 1.5 * TILE),
        )
    }

    fn build_statics(&mut self) {
        let map = &self.map;
        let static_rect = Rect::new(
            -TILE,
            -2.0 * TILE,
            (map.width as f32 + 2.0) * TILE,
            (map.height as f32 + 3.0) * TILE,
        );
        let mut low = Vec::new();
        // the same floor dressing as the live café: the worn path from the door to the
        // counter, scuffs, the doormat
        let find = |want: Tile| {
            let mut span: Option<(usize, usize, usize)> = None; // (row, x0, x1), lowest row
            for y in 0..map.height {
                for x in 0..map.width {
                    if map.get(x, y) == Some(want) {
                        span = match span {
                            Some((r, a, b)) if r == y => Some((r, a.min(x), b.max(x))),
                            _ => Some((y, x, x)),
                        };
                    }
                }
            }
            span
        };
        let door = find(Tile::Door);
        self.wall_sign_x = door
            .filter(|(r, _, _)| *r == 0)
            .map(|(_, a, b)| (a + b + 1) as f32 * 0.5 * TILE);
        let counter = find(Tile::Counter).map(|(r, a, b)| {
            (
                a as f32 * TILE,
                (b + 1) as f32 * TILE,
                (r + 1) as f32 * TILE - 8.0,
            )
        });
        // (in from a door in the back wall is down, from one in the front wall up)
        let inward = |r: usize| if r == 0 { 1.0 } else { -1.0 };
        let wear = cafe_wear_paths(
            door.map(|(r, a, b)| {
                (
                    vec2((a + b + 1) as f32 * 0.5, r as f32 + 0.5) * TILE,
                    inward(r),
                )
            }),
            counter,
        );
        let statics = self.statics.get_or_insert_with(StaticLayer::new);
        statics.build(static_rect, 2.0, || {
            for y in 0..map.height {
                for x in 0..map.width {
                    let tile = map.get(x, y).unwrap_or(Tile::Floor);
                    if !matches!(tile, Tile::Wall | Tile::Window) {
                        draw_floor(floor_kind(x, y), vec2(x as f32, y as f32));
                    }
                }
            }
            for y in 0..map.height {
                for x in 0..map.width {
                    let tile = map.get(x, y).unwrap_or(Tile::Floor);
                    if !matches!(tile, Tile::Wall | Tile::Window)
                        && floor_kind(x, y) == "floor_wood"
                    {
                        let p = vec2(x as f32, y as f32);
                        draw_floor_wear(p, &wear);
                        if tile != Tile::Door {
                            draw_floor_marks(p);
                        }
                    }
                }
            }
            if let Some((r, a, b)) = door {
                let span = (a as f32 * TILE, (b + 1) as f32 * TILE);
                draw_doormat(span, r as f32 * TILE, inward(r));
                // the doorstep out on the station side's sidewalk, above the back wall
                if r == 0 {
                    draw_doorstep_above(span, -1.5 * TILE, &SeasonLook::default());
                }
            }
            for y in 0..map.height {
                for x in 0..map.width {
                    let tile = map.get(x, y).unwrap_or(Tile::Floor);
                    if matches!(tile, Tile::Wall | Tile::Window | Tile::Door) {
                        let m = WallMask::compute(
                            x as i32,
                            y as i32,
                            |a, b| is_wall(map, a, b),
                            |a, b| is_floor(map, a, b),
                        );
                        let pos = vec2(x as f32, y as f32);
                        if m.is_low() {
                            low.push((pos, m, wall_kind(tile)));
                        } else {
                            draw_wall(pos, m, wall_kind(tile));
                            // the door in the back wall: out to the street above
                            if tile == Tile::Door && y == 0 && m.has(WallMask::FLOOR_S) {
                                let door = |x: usize| map.get(x, y) == Some(Tile::Door);
                                let west = x > 0 && door(x - 1);
                                draw_back_door(pos, m.height(), west, door(x + 1), true);
                            }
                        }
                    }
                }
            }
        });
        self.low_walls = low;
    }

    /// Draws the whole stage with `cam` (sets it). Leaves `cam` active.
    pub fn draw(&mut self, cam: &Camera2D, t: f32, actors: &[Actor]) {
        if self.lighting.is_none() {
            let mut l = Lighting::new();
            l.set_windows(self.glass.clone());
            self.lighting = Some(l);
        }
        if !self.statics.as_ref().is_some_and(|s| s.is_built()) {
            self.build_statics();
        }
        set_camera(cam);
        clear_background(pal::NIGHT_0);
        let ms = self.map.size_px();
        radial(
            ms.x / 2.0,
            ms.y / 2.0 + TILE,
            ms.x * 0.75,
            ms.y * 0.9,
            pal::VIOLET_NIGHT_1,
            alpha(pal::NIGHT_0, 0.0),
        );
        let train_p = self.train.unwrap_or(-1.0);
        draw_outside(self.street, t);
        draw_train(self.street, train_p, t);
        let sold = self.sold == Some(true);
        let lit = self.city_dark < 0.5;
        let wall_sign = self
            .wall_sign_x
            .map(|x| vec2(x, WALL_SIGN_BOTTOM + WALL_SIGN_DROP));
        if wall_sign.is_none() {
            let sign = vec2(21.0 * TILE, self.street.y + self.street.h - 0.35 * TILE);
            if sold {
                draw_nonstop_sign(sign, t);
            } else if lit {
                draw_holo_sign(sign, "Café Nocturne", t);
            }
        }
        self.weather.draw_rain(self.street, t);
        // people out on the station side go behind the café's walls (through the door in
        // the back wall they pass into the doorway)
        let mut oq = RenderQueue::new();
        for a in actors {
            let pose = a.pose(t);
            if !a.gone && a.alpha > 0.01 && pose.feet.y < OUTSIDE_FEET {
                push_actor(&mut oq, a, pose, t);
            }
        }
        oq.flush();
        if let Some(st) = &self.statics {
            st.draw();
        }
        // the sign on the wall over the door (after the walls: it hangs on them)
        if let Some(sign) = wall_sign {
            if sold {
                draw_nonstop_sign_on_wall(sign, t);
            } else if lit {
                draw_holo_sign_on_wall(sign, "Café Nocturne", t);
            }
        }
        for g in &self.glass {
            self.weather.draw_window_rain(*g, t);
        }
        let window = lamp_window(&self.glass, self.window_lamp);
        if let Some(win) = window {
            if sold {
                draw_ad_screen(win, t);
            } else {
                draw_window_lamp_glass(win, self.window_level(), t);
            }
        }

        let level = self.light_level();
        let mut q = RenderQueue::new();
        let mut states = Vec::with_capacity(self.furniture.len());
        let joins = crate::render::counter_joins(
            &self
                .furniture
                .iter()
                .map(|p| {
                    let tile = ((p.origin.x / TILE) as i32, (p.origin.y / TILE) as i32);
                    (p.sprite, tile, p.size)
                })
                .collect::<Vec<_>>(),
        );
        let lamp_gone = self.window_lamp_gone;
        let window_lamp = self.window_lamp;
        for (i, p) in self.furniture.iter().enumerate() {
            if lamp_gone && p.origin.distance(window_lamp) < 0.5 * TILE && p.is_lamp() {
                states.push(FurnitureState::default());
                continue;
            }
            let lamp_on = self.lamp[i] > 0.5;
            let st = FurnitureState {
                active: if p.is_lamp() {
                    lamp_on
                } else {
                    p.sprite != "drone_dock" || (t % 10.0) < 6.0
                },
                dirty: p.dirty,
                t,
                facing: p.facing,
                joins: joins[i],
            };
            states.push(st);
            q.push_furniture(p.sprite, p.origin, p.size, st);
        }
        for (pos, m, k) in &self.low_walls {
            q.push_wall(*pos, *m, *k);
        }
        let poses: Vec<PersonPose> = actors.iter().map(|a| a.pose(t)).collect();
        for (a, pose) in actors.iter().zip(&poses) {
            // (out on the station side: drawn behind the walls, before them)
            if a.gone || a.alpha <= 0.01 || pose.feet.y < OUTSIDE_FEET {
                continue;
            }
            push_actor(&mut q, a, *pose, t);
        }
        q.flush();

        // light
        let window_k = self.window_level();
        let lit = ambient_for(self.night_progress);
        let ambient = mix(ambient_blackout(), lit, level);
        let lighting = self.lighting.as_mut().expect("created above");
        lighting.begin(cam, ambient);
        lighting.set_time(t);
        lighting.add_window_light(0.35 + 0.65 * level);
        lighting.train_sweep(train_p, self.street);
        for (i, (p, st)) in self.furniture.iter().zip(&states).enumerate() {
            let k = if p.is_lamp() { self.lamp[i] } else { 1.0 };
            for mut l in furniture_lights(p.sprite, p.origin, p.size, st) {
                // switching on: a short warm flicker
                if k < 1.0 {
                    l.intensity *= k * (0.75 + 0.25 * (t * 41.0 + i as f32).sin().abs());
                }
                lighting.add_light(l);
            }
        }
        let town = 1.0 - self.city_dark;
        for l in &self.street_lights {
            let mut l = *l;
            l.intensity *= town;
            lighting.add_light(l);
        }
        lighting.add_light(
            Light::new(
                vec2(21.0 * TILE, self.street.y + self.street.h - 1.8 * TILE),
                3.0 * TILE,
                if sold { NONSTOP_CYAN } else { pal::INDIGO_GLOW },
                0.7 * if sold { 1.0 } else { town },
            )
            .flicker(if sold { 0.0 } else { 0.1 }),
        );
        if let Some(win) = window {
            let k = if sold { 1.0 } else { window_k };
            for l in window_spill_lights(win, self.street.y + self.street.h, !sold, k) {
                lighting.add_light(l);
            }
        }
        for (a, pose) in actors.iter().zip(&poses) {
            if a.gone {
                continue;
            }
            if a.hand_light {
                lighting.add_light(
                    Light::new(pose.feet - vec2(0.0, 30.0), 3.0 * TILE, pal::AMBER, 1.1)
                        .flicker(0.04),
                );
            } else if level < 0.5 {
                lighting.add_light(Light::actor_spot(pose.feet));
            }
        }
        lighting.apply();
    }
}

/// The heir's suitcase beside the feet (opening).
pub fn draw_suitcase(p: Vec2) {
    soft_shadow(p.x, p.y, 11.0, 3.5, 0.5);
    rrect_v(
        p.x - 9.0,
        p.y - 22.0,
        18.0,
        21.0,
        3.5,
        Color::from_hex(0x8a5a3c),
        Color::from_hex(0x5e3a28),
    );
    rrect_v(
        p.x - 9.0,
        p.y - 22.0,
        18.0,
        3.0,
        1.5,
        Color::from_hex(0xb07a52),
        Color::from_hex(0x8a5a3c),
    );
    draw_rectangle(p.x - 4.0, p.y - 27.0, 8.0, 2.0, Color::from_hex(0x3a2a22));
    draw_rectangle(p.x - 4.0, p.y - 27.0, 2.0, 5.0, Color::from_hex(0x3a2a22));
    draw_rectangle(p.x + 2.0, p.y - 27.0, 2.0, 5.0, Color::from_hex(0x3a2a22));
    draw_rectangle(p.x - 1.0, p.y - 18.0, 2.0, 15.0, alpha(pal::CREAM, 0.35));
}

fn is_wall(map: &Map, x: i32, y: i32) -> bool {
    x >= 0
        && y >= 0
        && matches!(
            map.get(x as usize, y as usize),
            Some(Tile::Wall | Tile::Window | Tile::Door)
        )
}

fn is_floor(map: &Map, x: i32, y: i32) -> bool {
    x >= 0
        && y >= 0
        && matches!(map.get(x as usize, y as usize), Some(t) if !matches!(t, Tile::Wall | Tile::Window | Tile::Door))
}

fn wall_kind(t: Tile) -> WallKind {
    match t {
        Tile::Window => WallKind::Window,
        Tile::Door => WallKind::Door,
        _ => WallKind::Plain,
    }
}

fn floor_kind(x: usize, y: usize) -> &'static str {
    if (11..=14).contains(&y) && x >= 15 {
        "floor_tile"
    } else if (1..=5).contains(&y) && x >= 22 {
        "floor_carpet"
    } else {
        "floor_wood"
    }
}

fn build_furniture(map: &Map) -> Vec<Piece> {
    let mut v = Vec::new();
    for y in 0..map.height {
        for x in 0..map.width {
            let (fx, fy) = (x as f32, y as f32);
            match map.get(x, y).unwrap_or(Tile::Floor) {
                Tile::Table => {
                    v.push(Piece::at("table_round_2", fx, fy, (1, 1)));
                    v.push(Piece::at("pendant_lamp", fx, fy, (1, 1)));
                }
                Tile::Chair => {
                    let f = if map.get(x + 1, y) == Some(Tile::Table) {
                        Facing::Right
                    } else {
                        Facing::Left
                    };
                    v.push(Piece::at("chair", fx, fy, (1, 1)).facing(f));
                }
                Tile::Counter => {
                    let id = if x == 19 { "register" } else { "bar_counter" };
                    v.push(Piece::at(id, fx, fy, (1, 1)));
                }
                Tile::CoffeeMachine => {
                    let id = if map.get(x.wrapping_sub(1), y) == Some(Tile::CoffeeMachine) {
                        "espresso_grinder"
                    } else {
                        "coffee_machine"
                    };
                    v.push(Piece::at(id, fx, fy, (1, 1)));
                }
                Tile::Stove => {
                    let id = if map.get(x.wrapping_sub(1), y) == Some(Tile::Stove) {
                        "oven"
                    } else {
                        "stove"
                    };
                    v.push(Piece::at(id, fx, fy, (1, 1)));
                }
                Tile::Sink => {
                    let id = if map.get(x.wrapping_sub(1), y) == Some(Tile::Sink) {
                        "dish_rack"
                    } else {
                        "sink"
                    };
                    v.push(Piece::at(id, fx, fy, (1, 1)));
                }
                _ => {}
            }
        }
    }
    v.extend([
        Piece::at("fridge", 22.0, 13.0, (1, 1)),
        Piece::at("trash_bin", 23.0, 13.0, (1, 1)),
        Piece::at("drone_dock", 27.0, 13.0, (1, 1)),
        Piece::at("menu_holo_board", 15.0, 10.0, (1, 1)),
        Piece::at("rug", 10.0, 4.0, (5, 3)),
        Piece::at("rug", 1.0, 12.0, (3, 2)),
        Piece::at("sofa", 24.0, 2.0, (2, 1)),
        Piece::at("armchair", 23.0, 4.0, (1, 1)),
        Piece::at("armchair", 26.0, 4.0, (1, 1)),
        Piece::at("table_square_4", 24.0, 4.0, (2, 1)),
        Piece::at("floor_lamp", 27.0, 2.0, (1, 1)),
        Piece::at("floor_lamp", 22.0, 2.0, (1, 1)),
        // grandma's lamp in the window (`WINDOW_LAMP`)
        Piece::at("floor_lamp", 6.0, 1.0, (1, 1)),
        Piece::at("plant_tall", 28.0, 1.0, (1, 1)),
        Piece::at("plant_tall", 1.0, 1.0, (1, 1)),
        Piece::at("plant_small", 28.0, 7.0, (1, 1)),
        Piece::at("plant_small", 8.0, 9.0, (1, 1)),
        Piece::at("plant_small", 14.0, 13.0, (1, 1)),
        Piece::at("bookshelf", 9.0, 1.0, (2, 1)),
        Piece::at("grandma_photo", 8.0, 1.0, (1, 1)),
        Piece::at("radio", 8.0, 1.0, (1, 1)),
        Piece::at("jukebox", 7.0, 14.0, (1, 1)),
        Piece::at("window_seat", 14.0, 1.0, (4, 1)),
        Piece::at("coat_rack", 4.0, 14.0, (1, 1)),
        Piece::at("candle", 27.0, 9.0, (1, 1)),
        Piece::at("pendant_lamp", 17.0, 13.0, (1, 1)),
        Piece::at("pendant_lamp", 20.0, 13.0, (1, 1)),
        Piece::at("pendant_lamp", 18.0, 10.0, (1, 1)),
        Piece::at("pendant_lamp", 23.0, 10.0, (1, 1)),
    ]);
    for x in [17.0, 19.0, 21.0, 23.0, 25.0] {
        v.push(Piece::at("stool", x, 9.0, (1, 1)));
    }
    v
}

/// A scene's actor into `q`: the suitcase beside them, grandma's lamp in Šindelář's arms.
pub fn push_actor<'a>(q: &mut RenderQueue<'a>, a: &'a Actor, pose: PersonPose, t: f32) {
    if a.suitcase {
        let feet = pose.feet;
        let side = if pose.facing == Facing::Left {
            16.0
        } else {
            -16.0
        };
        q.push_custom(feet.y + 0.5, move || draw_suitcase(feet + vec2(side, 0.0)));
    }
    if a.carry_lamp {
        // grandma's lamp carried at an angle across his body, lit, off the floor,
        // in his hands — it travels with him
        let feet = pose.feet;
        let (foot, dir, key) = match pose.facing {
            Facing::Left => (vec2(14.0, -28.0), vec2(-0.62, -0.78), 0.6),
            Facing::Right => (vec2(-14.0, -28.0), vec2(0.62, -0.78), 0.6),
            Facing::Down => (vec2(-12.0, -24.0), vec2(0.5, -0.86), 0.6),
            Facing::Up => (vec2(12.0, -26.0), vec2(-0.5, -0.86), -0.6),
        };
        let bob = if pose.pose == Pose::Walk {
            (t * 9.0).sin().abs() * 1.5
        } else {
            0.0
        };
        let skin = a.look.skin;
        let at = feet + foot - vec2(0.0, bob);
        q.push_custom(feet.y + key, move || {
            crate::render::exterior::draw_held_lamp(at, dir, 100.0, true, skin)
        });
    }
    q.push_person(&a.look, pose);
}

/// Feet above this (world px) are out on the station side — the sidewalk, the road, the
/// platform — drawn before the café's walls, which hide them; from it down to the café's
/// floor is the doorway through the back wall, drawn over it.
pub const OUTSIDE_FEET: f32 = -1.4 * TILE;

/// The bottom of the café's sign mounted on the wall top over a door in the back wall
/// (world px): just above the wall's face, so the sign sits on the wall over the doorway.
pub const WALL_SIGN_BOTTOM: f32 = -0.55 * TILE;

/// The door in the tall back wall (0.3.11), over the wall `draw_wall` drew on `tile` (`h` its
/// height): two door tiles side by side make one double door (`east`: the leaves meet at
/// this tile's east edge), and with `out` the wall's top above it is the doorway through the
/// wall to the street (worn boards, the light from inside), framed by jambs at its ends.
pub fn draw_back_door(tile: Vec2, h: f32, west: bool, east: bool, out: bool) {
    let x0 = tile.x * TILE;
    let face_bot = (tile.y + 1.0) * TILE;
    let face_top = face_bot - h;
    if out {
        // the doorway's floor through the wall's thickness (over the wall's cut)
        let (top, bot) = (face_top - TILE, face_top);
        rect_v(
            x0,
            top,
            TILE,
            TILE,
            Color::from_hex(0x4a3346),
            Color::from_hex(0x5e4050),
        );
        let mut y = top + 9.0;
        while y < bot - 2.0 {
            draw_line(
                x0,
                y,
                x0 + TILE,
                y,
                1.0,
                alpha(Color::from_hex(0x2a1c30), 0.5),
            );
            y += 11.0;
        }
        // the light from inside, under the door
        rect_v(
            x0,
            bot - 0.45 * TILE,
            TILE,
            0.45 * TILE,
            alpha(pal::AMBER, 0.0),
            alpha(pal::AMBER, 0.16),
        );
        // the jambs: the wall's cut ends here
        let jamb = Color::from_hex(0x2e2546);
        if !west {
            draw_rectangle(x0, top, 5.0, TILE, jamb);
            draw_line(
                x0 + 5.0,
                top,
                x0 + 5.0,
                bot,
                1.0,
                alpha(pal::LAVENDER_RIM, 0.3),
            );
        }
        if !east {
            draw_rectangle(x0 + TILE - 5.0, top, 5.0, TILE, jamb);
        }
    }
    if east {
        // the two leaves meet: the frame and the dark panels carried across the seam, the
        // meeting line, the two handles
        let x = x0 + TILE;
        rect_v(
            x - 11.0,
            face_top + 10.0,
            22.0,
            h - 10.0,
            pal::WOOD_LIGHT,
            pal::WOOD,
        );
        rect_v(
            x - 8.0,
            face_top + 14.0,
            16.0,
            h - 14.0,
            Color::from_hex(0x2a1f3c),
            Color::from_hex(0x3b2a40),
        );
        draw_line(
            x,
            face_top + 14.0,
            x,
            face_bot,
            1.5,
            Color::from_hex(0x1c1428),
        );
        let hy = face_top + 14.0 + (h - 14.0) * 0.52;
        for dx in [-6.0, 6.0] {
            draw_rectangle(x + dx - 1.5, hy - 7.0, 3.0, 14.0, Color::from_hex(0xd9a85c));
        }
    }
}
