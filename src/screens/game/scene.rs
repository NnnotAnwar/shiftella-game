//! The live café, drawn from the sim state with the render module (its documented frame
//! order): street + train + rain behind the back wall, the cached static layer (floors, tall
//! walls), a y-sorted queue (furniture, low front walls, people, props), lighting (ambient by
//! night progress, lamps, windows, blackout, train sweep, phone lights) and emotes on top.

use std::collections::HashMap;

use macroquad::prelude::*;

use super::scene_fx::{self as fx, Visuals};
use super::world_view::{self as wv, sim};
use crate::camera::WorldCamera;
use crate::content::Content;
use crate::cutscene::CutscenePlayer;
use crate::cutscene::scene::{
    OUTSIDE_FEET, WALL_SIGN_BOTTOM, draw_back_door, is_lamp_sprite, push_actor,
};
use crate::map::TILE;
use crate::render::colors as pal;
use crate::render::draw::{alpha, mix, radial};
use crate::render::indoor_weather as inw;
use crate::render::*;
use sim::{AgentRef, AgentView, World};

/// Seconds a train needs to cross the strip behind the café.
const TRAIN_SECONDS: f32 = 7.5;
/// Game minutes a hot drink on a table steams before it has cooled (a guest stays 20–30).
const COOL_MINUTES: f32 = 16.0;
/// The café's distance from the screen's left edge and from a card it keeps clear of
/// ([`WorldScene::overview_camera_beside`]), px.
const BESIDE_GAP: f32 = 8.0;

fn akey(a: AgentRef) -> (u8, u32) {
    match a {
        AgentRef::Staff(i) => (0, i),
        AgentRef::Guest(i) => (1, i),
    }
}

/// Hit-test result in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pick {
    Agent(AgentRef),
    Furniture(u32),
    Tile(i32, i32),
}

pub struct WorldScene {
    statics: Option<StaticLayer>,
    statics_key: u64,
    low_walls: Vec<(Vec2, WallMask, WallKind)>,
    glass: Vec<Rect>,
    lighting: Option<Lighting>,
    pub street: Rect,
    street_lights: Vec<Light>,
    looks: HashMap<(u64, bool, Option<String>), PersonLook>,
    /// Train crossing progress 0..1 (`None` = no train).
    pub train: Option<f32>,
    /// Emote start times (for the pop-in animation).
    emote_started: HashMap<(u8, u32), (Emote, f32)>,
    /// Cached views of this frame.
    pub people: Vec<AgentView>,
    size: (i32, i32),
    /// The grid's first row (`Grid::y0`: negative when the street is above the café) and the
    /// café's own rows (`0..cafe_h`, walls included).
    y0: i32,
    cafe_h: i32,
    /// Per agent: (feet at the previous tick, feet at the last tick, that tick).
    tracks: HashMap<(u8, u32), (Vec2, Vec2, u64)>,
    /// The station cat walking after Karolina, the same way (feet at the previous step, at
    /// the last step, that step).
    cat_track: Option<(Vec2, Vec2, u64)>,
    /// Its feet this frame (interpolated), while it follows her.
    cat_feet: Option<Vec2>,
    /// Sim steps run so far (counted by the screen). People's feet are interpolated between
    /// the last two *steps*, not night ticks: the night tick stands still during the
    /// preparation half hour while everyone walks.
    pub sim_steps: u64,
    /// Guests served by Karolina: their cup glyph (+ latte art) on the table.
    pub served: HashMap<u32, (CupGlyph, Option<LatteArt>)>,
    /// The people's action clock (real seconds; the screen stops it while the game is
    /// paused): walk cycles, work hands, a seated guest's sips and glances. Breathing,
    /// blinking, steam and the weather keep the frame's `t`.
    pub life_t: f32,
    /// A seated guest's order: what and since which sim step it stands on the table (the
    /// steam over a hot drink thins out as it cools).
    order_since: HashMap<u32, (String, u64)>,
    /// Dirt blots being mopped: tile → `t` when the mop went over it (a little shine).
    pub shine: Vec<((i32, i32), f32)>,
    /// Tonight's season / theme / garlands (read from the sim each frame).
    pub vis: Visuals,
    /// Garlands over the back windows and along the counter, fairy lights (winter theme).
    garlands: Option<(crate::render::Garlands, crate::render::Garlands)>,
    fairy: Option<crate::render::Garlands>,
    /// Moment markers drawn last frame (id, marker): the screen hit-tests their orbs.
    pub markers: Vec<(String, MomentMarker)>,
    marker_born: HashMap<String, f32>,
    /// The moment marker under the mouse (it grows a little).
    pub hover_moment: Option<String>,
    /// The coziness meter is hovered: its weakest part (index into `CozyComponent::ALL`).
    pub cozy_hint: Option<usize>,
    /// World rects the night's light leaves as they are (the house-drink board's face: no
    /// window panes or murk across its chalk), set by the screen each frame.
    pub steady_light: Vec<Rect>,
    /// World rects no pendant lamp's shade is drawn over (the board's chalk outside build
    /// mode; in build mode every lamp shows, so the player sees what they place), set by the
    /// screen each frame.
    pub shade_free: Vec<Rect>,
    /// `t` when the blackout candles were lit (they light up table by table).
    candles_since: Option<f32>,
    /// The scene has seen the candles out (by day, before a blackout's are lit): only then do
    /// they light up table by table; a scene that opens with them burning (a load, a jump
    /// into the night) shows them lit at once.
    candles_seen_out: bool,
    /// Real seconds per game minute at ×1 (marker fade).
    pub sec_per_minute: f32,
    /// `t` when the doors opened tonight (the door sign flips).
    pub doors_opened_at: Option<f32>,
    /// Placed pieces not drawn this frame (build mode: the group being dragged).
    pub hidden_furniture: Vec<u32>,
    /// The sidewalk in front of the café (world rect of the street rows) and the door's x
    /// range over it: wet reflections, the lamp pools, the doorstep.
    sidewalk: Option<Rect>,
    door_x: Option<(f32, f32)>,
    /// The back wall's spots for the restored station photos and platform clock (world px).
    wall_spots: (Option<Vec2>, Option<Vec2>),
    /// The door is in the back wall, out onto the station side's sidewalk (0.3.11): its
    /// light and reflection go there (that sidewalk is the street's, `outside`).
    door_above: bool,
    /// What the weather brought in through the door: who came in out of the rain or the
    /// snow, and their wet footprints (`indoor_weather`). Stepped once per sim step.
    pub trail: super::indoor_weather::WetTrail,
    trail_step: u64,
}

impl Default for WorldScene {
    fn default() -> Self {
        Self::new()
    }
}

/// Kind of a grid tile for walls.
fn is_wall_kind(k: sim::TileKind) -> bool {
    matches!(
        k,
        sim::TileKind::Wall | sim::TileKind::Window | sim::TileKind::Door
    )
}

impl WorldScene {
    pub fn new() -> WorldScene {
        WorldScene {
            statics: None,
            statics_key: 0,
            low_walls: Vec::new(),
            glass: Vec::new(),
            lighting: None,
            street: Rect::new(0.0, 0.0, 1.0, 1.0),
            street_lights: Vec::new(),
            looks: HashMap::new(),
            train: None,
            emote_started: HashMap::new(),
            people: Vec::new(),
            size: (30, 18),
            y0: 0,
            cafe_h: 16,
            tracks: HashMap::new(),
            cat_track: None,
            cat_feet: None,
            sim_steps: 0,
            served: HashMap::new(),
            life_t: 0.0,
            order_since: HashMap::new(),
            shine: Vec::new(),
            vis: Visuals::default(),
            garlands: None,
            fairy: None,
            markers: Vec::new(),
            marker_born: HashMap::new(),
            hover_moment: None,
            cozy_hint: None,
            steady_light: Vec::new(),
            shade_free: Vec::new(),
            candles_since: None,
            candles_seen_out: false,
            sec_per_minute: 1.5,
            doors_opened_at: None,
            hidden_furniture: Vec::new(),
            sidewalk: None,
            door_x: None,
            wall_spots: (None, None),
            door_above: false,
            trail: Default::default(),
            trail_step: u64::MAX,
        }
    }

    /// The café's floor (world px): below the back wall's row, inside the walls. Outside it
    /// is the street, the platform side and the doorway.
    pub fn hall_rect(&self) -> Rect {
        Rect::new(
            0.5 * TILE,
            0.9 * TILE,
            (self.size.0 as f32 - 1.0) * TILE,
            (self.cafe_h as f32 - 1.4) * TILE,
        )
    }

    /// The trail's clock: game minutes from the sim steps the screen has run.
    pub(crate) fn trail_minute(&self) -> f32 {
        self.sim_steps as f32 / sim::TICKS_PER_MINUTE as f32
    }

    /// Café interior size in world px (without the sidewalk rows).
    pub fn cafe_px(&self) -> Vec2 {
        vec2(self.size.0 as f32, self.indoor_rows() as f32) * TILE
    }

    fn indoor_rows(&self) -> i32 {
        self.cafe_h.max(1)
    }

    /// The street runs below the café (an old save's café, its door in the front wall), not
    /// above it on the station side.
    fn street_below(&self) -> bool {
        self.y0 + self.size.1 > self.cafe_h
    }

    /// Feet out on the street (the cold, the rain): above the café's back wall, or below its
    /// front wall in an old save.
    fn outdoors(&self, feet_y: f32) -> bool {
        feet_y < 0.0 || feet_y > self.indoor_rows() as f32 * TILE
    }

    /// The world area worth looking at (camera clamp): street strip, café, sidewalk.
    pub fn bounds(&self) -> Rect {
        let w = self.size.0 as f32 * TILE;
        let (top, bottom) = if self.street_below() {
            (
                self.street.y + 1.5 * TILE,
                (self.y0 + self.size.1) as f32 * TILE + 1.0 * TILE,
            )
        } else {
            // (the overview reaches higher, the road above the sidewalk under the top HUD, and
            // lower, under the bottom bar: the clamp must not pull it back)
            (self.street.y, (self.cafe_h as f32 + 1.5) * TILE)
        };
        Rect::new(-TILE, top, w + 2.0 * TILE, bottom - top)
    }

    /// A camera that shows the whole café (+ the sidewalk) between the HUD bars: the sidewalk
    /// by its door, above the back wall (people walk by and come in there) or below the front
    /// wall (an old save's café). With the door facing the station: the sidewalk and the
    /// road's near lane below the top HUD rows (passengers cross it to the door), the front
    /// wall a thin edge above the bottom bar.
    pub fn overview_camera(&self, screen: Rect) -> WorldCamera {
        self.overview_camera_beside(screen, 0.0)
    }

    /// [`Self::overview_camera`] with `reserve` px at the screen's right edge kept clear —
    /// the day's planner card (at 16:10 / 1280 wide it lay over the café's right end): the
    /// café moves left just far enough ([`Self::beside_x`]), and zooms out only when even
    /// then it would not fit beside the card. `reserve` 0 is the overview as it always was.
    pub fn overview_camera_beside(&self, screen: Rect, reserve: f32) -> WorldCamera {
        let (top, bottom, area_top, area_bottom) = if self.street_below() {
            (
                -TILE,
                (self.size.1 as f32 - 0.4) * TILE,
                screen.h * 0.11,
                screen.h * 0.91,
            )
        } else {
            // (the top HUD rows, the guest strip and the buttons under it, end ≈ 155 px down
            // whatever the window: below them at a small window too)
            (
                -4.5 * TILE,
                (self.cafe_h as f32 - 0.75) * TILE,
                (screen.h * 0.19).max(165.0),
                screen.h * 0.925,
            )
        };
        let view = Rect::new(
            -0.3 * TILE,
            top,
            (self.size.0 as f32 + 0.6) * TILE,
            bottom - top,
        );
        let area = Rect::new(
            screen.x,
            screen.y + area_top,
            screen.w,
            area_bottom - area_top,
        );
        let mut cam = WorldCamera::fit(view.size(), area);
        cam.center += view.point();
        if reserve > 0.0 {
            let free = Rect::new(
                area.x,
                area.y,
                (area.w - reserve - BESIDE_GAP).max(area.w * 0.4),
                area.h,
            );
            let z = WorldCamera::fit(view.size(), free).zoom.min(cam.zoom);
            // (the same vertical framing at that zoom)
            let sc = crate::camera::screen_px().size() / 2.0;
            cam.zoom = z;
            cam.center.y = view.y + view.h / 2.0 - (area.center().y - sc.y) / z;
            cam.center.x = self.beside_x(cam.center.x, z, screen.w, reserve);
        }
        cam
    }

    /// The camera's x on the stage with `reserve` px at the right edge kept clear: the whole
    /// stage on screen → centred, moved left only as far as the café's right end needs to
    /// clear the reserve (its left end stays on screen); a closer view → anywhere on the
    /// stage, its right end allowed to pass under the reserve.
    fn beside_x(&self, x: f32, zoom: f32, sw: f32, reserve: f32) -> f32 {
        let b = self.bounds();
        let half = sw / zoom / 2.0;
        if b.w <= 2.0 * half {
            let mid = b.x + b.w / 2.0;
            if reserve <= 0.0 {
                return mid;
            }
            let w = self.size.0 as f32 * TILE;
            let right = sw / 2.0 + (w - mid) * zoom;
            let left = sw / 2.0 - mid * zoom;
            let need = (right - (sw - reserve)).max(0.0);
            let room = (left - BESIDE_GAP).max(0.0);
            mid + need.min(room) / zoom
        } else {
            x.clamp(b.x + half, b.x + b.w - half + reserve.max(0.0) / zoom)
        }
    }

    /// Keeps the camera on the stage (no black void beside the café).
    pub fn clamp_camera(&self, cam: &mut WorldCamera) {
        self.clamp_camera_beside(cam, 0.0);
    }

    /// [`Self::clamp_camera`] with `reserve` px at the right edge kept clear (the day's
    /// planner card, see [`Self::overview_camera_beside`]).
    pub fn clamp_camera_beside(&self, cam: &mut WorldCamera, reserve: f32) {
        let fit = WorldCamera::fit(
            self.bounds().size(),
            Rect::new(0.0, 0.0, screen_width(), screen_height()),
        );
        cam.zoom = cam.zoom.max(fit.zoom * 0.8);
        let half = vec2(screen_width(), screen_height()) / cam.zoom / 2.0;
        let b = self.bounds();
        let clamp = |c: f32, lo: f32, hi: f32, h: f32| {
            if hi - lo <= 2.0 * h {
                (lo + hi) / 2.0
            } else {
                c.clamp(lo + h, hi - h)
            }
        };
        cam.center = vec2(
            self.beside_x(cam.center.x, cam.zoom, screen_width(), reserve),
            clamp(cam.center.y, b.y, b.y + b.h, half.y),
        );
    }

    pub fn look(&mut self, l: &sim::LookRef) -> PersonLook {
        let key = (l.seed, l.staff, l.preset.clone());
        *self.looks.entry(key).or_insert_with(|| wv::look_of(l))
    }

    /// Start a train crossing (called on `SimEvent::TrainPassing`).
    pub fn start_train(&mut self) {
        self.train = Some(0.0);
    }

    /// Animation step (real seconds, already scaled by the game speed if wanted).
    pub fn update(&mut self, dt: f32) {
        // automation: `SHIFTELLA_TRAIN_P=0.4` freezes a passing train at that point
        static TRAIN_P: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
        if let Some(p) = *TRAIN_P.get_or_init(|| {
            std::env::var("SHIFTELLA_TRAIN_P")
                .ok()
                .and_then(|v| v.parse().ok())
        }) {
            self.train = Some(p);
            return;
        }
        if let Some(p) = &mut self.train {
            *p += dt / TRAIN_SECONDS;
            if *p > 1.05 {
                self.train = None;
            }
        }
    }

    fn statics_key(world: &World, vis: &Visuals) -> u64 {
        let g = world.grid();
        let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ (g.width as u64) << 32 ^ g.height as u64;
        h ^= vis.static_key();
        for t in &g.tiles {
            h = (h ^ (t.kind as u64 * 7 + t.floor as u64 + 1)).wrapping_mul(0x0100_0000_01b3);
        }
        h
    }

    /// The café's size, its rows and the street strip from the world's grid (the camera's
    /// framing needs them before the first frame is drawn: the door may face the station).
    pub fn sync_layout(&mut self, world: &World) {
        let g = world.grid();
        self.size = (g.width, g.height);
        self.y0 = g.y0;
        self.cafe_h = g.cafe_rows().end;
        self.street = Rect::new(
            -8.0 * TILE,
            -10.0 * TILE,
            (g.width as f32 + 16.0) * TILE,
            8.55 * TILE,
        );
    }

    fn rebuild_statics(&mut self, world: &World, content: &Content) {
        crate::profile::count(crate::profile::Counter::Statics, 1);
        let g = world.grid();
        let vis = self.vis;
        let look = vis.look;
        self.sync_layout(world);
        let w = g.width;
        self.street_lights = outside_lights(self.street);
        let tile = |x: i32, y: i32| g.tile(x, y);
        // (the back wall's thickness above row 0 is not drawn: the outside is the street's)
        let is_wall = |x: i32, y: i32| y >= 0 && tile(x, y).is_some_and(|t| is_wall_kind(t.kind));
        let is_floor =
            |x: i32, y: i32| tile(x, y).is_some_and(|t| matches!(t.kind, sim::TileKind::Floor));
        self.glass.clear();
        for y in 0..g.height {
            for x in 0..g.width {
                if tile(x, y).is_some_and(|t| t.kind == sim::TileKind::Window) {
                    self.glass.push(window_glass_rect(vec2(x as f32, y as f32)));
                }
            }
        }
        let rect = Rect::new(
            -TILE,
            -2.0 * TILE,
            (g.width as f32 + 2.0) * TILE,
            (g.height as f32 + 3.0) * TILE,
        );
        let mut low = Vec::new();
        // the door (bottom-most door tiles) and the sidewalk rows below the café
        let mut door: Option<(i32, i32, i32)> = None; // (row, x0, x1)
        let mut street_rows: Option<(i32, i32)> = None;
        for y in 0..g.height {
            for x in 0..g.width {
                match tile(x, y).map(|t| t.kind) {
                    Some(sim::TileKind::Door) => {
                        door = match door {
                            Some((r, a, b)) if r == y => Some((r, a.min(x), b.max(x))),
                            Some(d) if d.0 > y => Some(d),
                            _ => Some((y, x, x)),
                        }
                    }
                    Some(sim::TileKind::Street) => {
                        street_rows =
                            Some(street_rows.map_or((y, y), |(a, b)| (a.min(y), b.max(y))))
                    }
                    _ => {}
                }
            }
        }
        self.door_x = door.map(|(_, a, b)| (a as f32 * TILE, (b + 1) as f32 * TILE));
        // a door in the back wall opens onto the street above (a new café's); one lower down
        // onto an old save's sidewalk below
        self.door_above = door.is_some_and(|(r, a, _)| {
            tile(a, r - 1).is_some_and(|t| t.kind == sim::TileKind::Street)
        });
        let inward = if self.door_above { 1.0 } else { -1.0 };
        self.sidewalk = street_rows.map(|(a, b)| {
            Rect::new(
                0.0,
                a as f32 * TILE,
                w as f32 * TILE,
                (b - a + 1) as f32 * TILE,
            )
        });
        let counter = fx::counter_span(world, content);
        let wear = cafe_wear_paths(
            door.map(|(r, a, b)| {
                (
                    vec2((a + b + 1) as f32 * 0.5, r as f32 + 0.5) * TILE,
                    inward,
                )
            }),
            counter,
        );
        let door_row = door.map(|d| d.0 as f32 * TILE);
        let (sidewalk, door_x, door_above) = (self.sidewalk, self.door_x, self.door_above);
        let statics = self.statics.get_or_insert_with(StaticLayer::new);
        // the hall wears the theme; the bar and the kitchen (tiles) keep the base look
        set_decor(vis.style);
        statics.build(rect, 2.0, || {
            for y in 0..g.height {
                for x in 0..g.width {
                    let Some(t) = tile(x, y) else { continue };
                    let p = vec2(x as f32, y as f32);
                    match t.kind {
                        sim::TileKind::Wall | sim::TileKind::Window => {}
                        _ => {
                            let kind = t.floor.id();
                            if kind == "floor_tile" {
                                with_decor(ThemeStyle::DEFAULT, || draw_floor(kind, p));
                            } else {
                                draw_floor(kind, p);
                            }
                            draw_floor_season(kind, p, &look);
                            // the doorstep: a wet leaf, slushy footprints (inside the door in
                            // the back wall, or in an old save's front wall)
                            let door = |y: i32| {
                                y >= 0 && tile(x, y).is_some_and(|b| b.kind == sim::TileKind::Door)
                            };
                            if t.kind == sim::TileKind::Floor && (door(y + 1) || door(y - 1)) {
                                draw_doorstep_season(p, &look);
                            }
                        }
                    }
                }
            }
            // the floor's life: the worn path, scuffs (over every floor tile, under the walls)
            for y in 0..g.height {
                for x in 0..g.width {
                    let Some(t) = tile(x, y) else { continue };
                    if t.floor != sim::Floor::Wood
                        || !matches!(t.kind, sim::TileKind::Floor | sim::TileKind::Door)
                    {
                        continue;
                    }
                    let p = vec2(x as f32, y as f32);
                    draw_floor_wear(p, &wear);
                    // (waxed: the scuffs are gone, the old path still shows)
                    if t.kind == sim::TileKind::Floor && vis.restore.parquet != restore::Stage::Done
                    {
                        draw_floor_marks(p);
                    }
                }
            }
            // «Lida's café, restored»: the parquet waxed (the whole hall)
            if vis.restore.parquet == restore::Stage::Done {
                for y in 0..g.height {
                    for x in 0..g.width {
                        if tile(x, y).is_some_and(|t| {
                            t.kind == sim::TileKind::Floor
                                && t.floor == sim::Floor::Wood
                                && t.room == sim::Room::Hall
                        }) {
                            restore::draw_parquet_wax(vec2(x as f32, y as f32));
                        }
                    }
                }
            }
            if let (Some(d), Some(y)) = (door_x, door_row) {
                draw_doormat(d, y, inward);
                if door_above {
                    // the doorstep on the station side's cobbles, above the back wall
                    draw_doorstep_above(d, y - 1.5 * TILE, &look);
                }
            }
            if let Some((x0, x1, front)) = counter {
                draw_bar_mat(x0 + 0.3 * TILE, x1 - 0.3 * TILE, front + 8.0);
            }
            if let Some(r) = sidewalk {
                draw_sidewalk_static(r, door_x, &look);
            }
            for y in 0..g.height {
                for x in 0..g.width {
                    let Some(t) = tile(x, y) else { continue };
                    if !is_wall_kind(t.kind) {
                        continue;
                    }
                    let m = WallMask::compute(x, y, is_wall, is_floor);
                    let kind = match t.kind {
                        sim::TileKind::Window => WallKind::Window,
                        sim::TileKind::Door => WallKind::Door,
                        _ => WallKind::Plain,
                    };
                    let pos = vec2(x as f32, y as f32);
                    if m.is_low() {
                        low.push((pos, m, kind));
                    } else {
                        draw_wall(pos, m, kind);
                        // the door in the back wall: one double door, and its doorway
                        // through the wall's thickness out to the street
                        if kind == WallKind::Door && m.has(WallMask::FLOOR_S) {
                            let door =
                                |x: i32| tile(x, y).is_some_and(|e| e.kind == sim::TileKind::Door);
                            let out =
                                tile(x, y - 1).is_some_and(|e| e.kind == sim::TileKind::Street);
                            draw_back_door(pos, m.height(), door(x - 1), door(x + 1), out);
                        }
                    }
                }
            }
        });
        self.low_walls = low;
        self.wall_spots = fx::back_wall_spots(g);
        if let Some(l) = &mut self.lighting {
            l.set_windows(self.glass.clone());
        }
        self.garlands = Some(fx::garlands(&self.glass, fx::counter_span(world, content)));
        self.fairy = Some(fx::fairy_lights(g.width));
    }

    /// Refreshes cached people views (call once per frame before drawing / picking).
    /// `alpha` = fraction of the next tick already elapsed: feet are interpolated between
    /// the last two sim ticks so walking is smooth at 60 fps.
    pub fn refresh(&mut self, world: &World, now: f32, alpha: f32) {
        self.people = world.staff_views();
        self.people.extend(world.guest_views());
        let tick = self.sim_steps;
        let a = alpha.clamp(0.0, 1.0);
        // the weather brought in through the door: once per sim step, on the steps' own feet
        if self.trail_step != tick {
            self.trail_step = tick;
            let hall = self.hall_rect();
            let brought = super::indoor_weather::Brought::of(world.weather());
            let now = self.trail_minute();
            let feet = self.people.iter().map(|v| {
                (
                    akey(v.agent),
                    vec2(v.feet.0, v.feet.1),
                    v.seat_tile.is_some(),
                )
            });
            self.trail.step(hall, feet, now, brought);
        }
        for v in self.people.iter_mut() {
            let k = akey(v.agent);
            let cur = vec2(v.feet.0, v.feet.1);
            let e = self.tracks.entry(k).or_insert((cur, cur, tick));
            if e.2 != tick {
                e.0 = e.1;
                e.1 = cur;
                e.2 = tick;
            }
            if e.0.distance(e.1) < 1.5 * TILE && v.seat_tile.is_none() {
                let p = e.0.lerp(e.1, a);
                v.feet = (p.x, p.y);
            }
        }
        // the cat after Karolina: its own steps, smoothed like everyone's
        self.cat_feet = world.cat_walk_pos().map(|p| {
            let cur = fx::cat_feet(p);
            let e = self.cat_track.get_or_insert((cur, cur, tick));
            if e.2 != tick {
                e.0 = e.1;
                e.1 = cur;
                e.2 = tick;
            }
            if e.0.distance(e.1) < 2.0 * TILE {
                e.0.lerp(e.1, a)
            } else {
                cur
            }
        });
        if self.cat_feet.is_none() {
            self.cat_track = None;
        }
        let alive: Vec<(u8, u32)> = self.people.iter().map(|v| akey(v.agent)).collect();
        self.tracks.retain(|k, _| alive.contains(k));
        let mut seen = Vec::with_capacity(self.people.len());
        for v in &self.people {
            seen.push(akey(v.agent));
            match v.emote.map(wv::emote) {
                Some(e) => {
                    let entry = self.emote_started.entry(akey(v.agent)).or_insert((e, now));
                    if entry.0 != e {
                        *entry = (e, now);
                    }
                }
                None => {
                    self.emote_started.remove(&akey(v.agent));
                }
            }
        }
        self.emote_started.retain(|k, _| seen.contains(k));
    }

    /// Draws the whole café. Leaves `cam` active.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        world: &World,
        content: &Content,
        cam: &Camera2D,
        t: f32,
        selected: Option<AgentRef>,
        hovered: Option<AgentRef>,
        extra: &mut dyn FnMut(&mut RenderQueue),
    ) {
        self.draw_with(world, content, cam, t, selected, hovered, extra, None);
    }

    /// Draws the live café as the set of a story cutscene: the player's camera, actors,
    /// train and lamps (dark café, the lighting-up cascade) over the real map, furniture,
    /// weather and the frozen night. People the scene plays itself are hidden here.
    pub fn draw_cutscene(
        &mut self,
        world: &World,
        content: &Content,
        t: f32,
        player: &CutscenePlayer,
    ) {
        let cam = player.world_camera();
        self.draw_with(
            world,
            content,
            &cam,
            t,
            None,
            None,
            &mut |_| {},
            Some(player),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_with(
        &mut self,
        world: &World,
        content: &Content,
        cam: &Camera2D,
        t: f32,
        selected: Option<AgentRef>,
        hovered: Option<AgentRef>,
        extra: &mut dyn FnMut(&mut RenderQueue),
        cs: Option<&CutscenePlayer>,
    ) {
        if self.lighting.is_none() {
            self.lighting = Some(Lighting::new());
        }
        self.vis = fx::visuals(world, content);
        let vis = self.vis;
        let look = vis.look;
        let counter = fx::counter_span(world, content);
        let ckey = counter.map_or(0, |c| (c.0 as u64) << 40 ^ (c.1 as u64) << 20 ^ c.2 as u64);
        let key = Self::statics_key(world, &vis) ^ ckey;
        crate::profile::mark("world.pre");
        if key != self.statics_key || !self.statics.as_ref().is_some_and(|s| s.is_built()) {
            self.rebuild_statics(world, content);
            self.statics_key = key;
            if let Some(l) = &mut self.lighting {
                l.set_windows(self.glass.clone());
            }
        }
        let blackout = world.blackout();
        let mut weather = wv::rain_of(world.weather());
        // the opening always arrives in the rain
        if cs.is_some_and(|p| p.current_id() == "opening") && weather.intensity < 0.5 {
            weather = Weather::default();
        }
        // the weather inside (`indoor_weather`): the storm's lightning through the windows,
        // fog against the glass, the panes misting late in a full house
        let sky = world.weather();
        let flash = if sky == crate::content::Weather::Storm && !world.blackout() {
            // automation: `SHIFTELLA_LIGHTNING=0.55` holds a flash for the screenshot
            static HOLD: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
            HOLD.get_or_init(|| {
                std::env::var("SHIFTELLA_LIGHTNING")
                    .ok()
                    .and_then(|v| v.parse().ok())
            })
            .unwrap_or_else(|| inw::lightning(t, 1.0))
                // calm motion: no flashes at all (the storm still shows in the rain)
                * crate::ui::motion::amount()
        } else {
            0.0
        };
        let fog = if sky == crate::content::Weather::Fog {
            1.0
        } else {
            0.0
        };
        let mist = if world.phase() == sim::Phase::Night {
            let seats = super::hud::capacity(content, world).max(1) as f32;
            inw::window_mist(
                world.night_progress(),
                world.guests_inside() as f32 / seats,
                matches!(
                    sky,
                    crate::content::Weather::Snow | crate::content::Weather::Storm
                ),
                sky.is_wet(),
            )
        } else {
            0.0
        };
        let trail_now = self.trail_minute();
        // stage lights: 1 = the café as the sim has it, 0 = dark and closed
        // the preparation half hour: the café lights come up over its first minutes
        let warm_up = if cs.is_none() && world.in_prep() {
            let k = (world.prep_progress() / 0.2).clamp(0.0, 1.0);
            0.55 + 0.45 * k * k * (3.0 - 2.0 * k)
        } else {
            1.0
        };
        let level = cs.map_or(warm_up, |p| {
            let l = p.scene.light_level();
            // closing time in the endings: dawn already greys the room, it never goes black
            if p.current_id().starts_with("ending") {
                0.3 + 0.7 * l
            } else {
                l
            }
        });
        let lamp_k = |sprite: &str, origin: Vec2| match cs {
            Some(p) if is_lamp_sprite(sprite) => p.scene.lamp_at(origin),
            _ => 1.0,
        };
        // Lida's lamp in the window: (top-left px, uid, lit 0..1). It has a battery — a power
        // cut doesn't put it out (the sim agrees, `sim::lamp`); a scene may light it or put it
        // out on its own.
        let window_lamp = world
            .window_light(content)
            .and_then(|uid| world.furniture_by_uid(uid))
            .map(|p| {
                let origin = vec2(p.x as f32, p.y as f32) * TILE;
                let k = match cs {
                    Some(s) if s.scene.window_staged() => s.scene.lamp_at(origin),
                    Some(s) => s.scene.lamp_at(origin) * if p.on { 1.0 } else { 0.0 },
                    None if p.on => 1.0,
                    None => 0.0,
                };
                (origin, p.uid, k)
            });
        // the façade: the franchise's sign and promo screen after the sale; the town dark in
        // the storm
        let sold = cs
            .and_then(|p| p.scene.sold)
            .unwrap_or_else(|| world.sold_to_franchise());
        let city_dark = cs
            .map_or(0.0, |p| p.scene.city_dark())
            .max(if world.city_dark() { 1.0 } else { 0.0 });
        // the franchise's sign and screen need the grid: dark when the town is (the storm)
        let sold_lit = sold && city_dark < 0.5;
        // the window the promo screen fills: the lamp's, or the one it stood in
        let promo_window = world
            .window_lamp_spot()
            .map(|(x, y)| vec2(x as f32, y as f32) * TILE)
            .or(window_lamp.map(|w| w.0))
            .and_then(|o| lamp_window(&self.glass, o));
        set_decor(vis.style);
        set_camera(cam);
        clear_background(pal::NIGHT_0);
        let ms = vec2(
            self.size.0 as f32,
            (self.y0 + self.size.1).max(self.cafe_h) as f32,
        ) * TILE;
        radial(
            ms.x / 2.0,
            ms.y / 2.0 + TILE,
            ms.x * 0.75,
            ms.y * 0.9,
            pal::VIOLET_NIGHT_1,
            alpha(pal::NIGHT_0, 0.0),
        );
        // people (in a cutscene: the frozen night minus the ones the scene plays itself)
        let mut looks = Vec::with_capacity(self.people.len());
        let all_people = std::mem::take(&mut self.people);
        let staged_people: Vec<AgentView>;
        let people: &[AgentView] = match cs {
            None => &all_people,
            Some(p) => {
                let staged: Vec<&str> = p.stage_cast().collect();
                staged_people = all_people
                    .iter()
                    .filter(|v| !staged.contains(&wv::cast_id(&v.look)))
                    .cloned()
                    .map(|mut v| {
                        // the clock is stopped: nobody walks on the spot
                        if v.pose == sim::Pose::Walk {
                            v.pose = sim::Pose::Idle;
                        }
                        v
                    })
                    .collect();
                &staged_people
            }
        };
        for v in people {
            looks.push(self.look(&v.look));
        }
        let life_t = self.life_t;
        let late = late_share(world.minute());
        let poses: Vec<PersonPose> = people
            .iter()
            .map(|v| PersonPose {
                // breathing and blinking go on; the gestures follow the action clock
                t,
                ..wv::person_pose(v, life_t)
            })
            .collect();
        let train_p = match cs {
            Some(p) => p.train_progress().unwrap_or(-1.0),
            None => self.train.unwrap_or(-1.0),
        };
        crate::profile::mark("world.bg");
        // small round shapes get as many segments as their size on screen needs
        // (`render::draw::set_detail_scale`; back to full detail at the end)
        let fb_w = cam
            .render_target
            .as_ref()
            .map_or(macroquad::miniquad::window::screen_size().0, |rt| {
                rt.texture.width()
            });
        crate::render::draw::set_detail_scale(cam.zoom.x.abs() * fb_w * 0.5);
        // the pavement is baked in screen pixels while the world goes straight to the screen
        crate::render::set_pavement_bake(cam.render_target.is_none().then(|| {
            let (w, h) = macroquad::miniquad::window::screen_size();
            (w as u32, h as u32)
        }));
        draw_outside_at(self.street, t, &world.town().name);
        // a special night's fireworks over the town (Silvestr's midnight; drawn after the light)
        let fireworks = fx::fireworks_show(world, content);
        // (the burst area follows what the camera shows of the outside, clear of the top HUD
        // and the waiting strip)
        let fw_sky = crate::render::fireworks::sky_rect(
            self.street,
            cam.screen_to_world(vec2(0.0, screen_height() * 0.21)).y,
        );
        // (the bursts are drawn after the light, like the fairy lights' glow; their colour
        // lights the windows)
        let (fw_col, fw_k) = crate::render::fireworks::window_tint(fw_sky, fireworks, t);
        crate::profile::mark("world.outside");
        draw_outside_season(self.street, &look, t);
        draw_train(self.street, train_p, t);
        crate::profile::mark("world.outside_season_train");
        // the café's sign: on its post on the sidewalk (an old save's street below), or on
        // the wall over the door facing the station (drawn with the walls, below)
        let wall_sign = self
            .door_x
            .filter(|_| self.door_above)
            .map(|(a, b)| vec2((a + b) / 2.0, WALL_SIGN_BOTTOM + WALL_SIGN_DROP));
        let draw_sign = |sign: Vec2, on_wall: bool| {
            if sold {
                if sold_lit {
                    if on_wall {
                        draw_nonstop_sign_on_wall(sign, t);
                    } else {
                        draw_nonstop_sign(sign, t);
                    }
                }
            } else if city_dark < 0.5 {
                if on_wall {
                    draw_holo_sign_on_wall(sign, world.cafe_name(), t);
                } else {
                    draw_holo_sign(sign, world.cafe_name(), t);
                }
                draw_sign_season(sign, world.cafe_name(), &look, t);
            }
        };
        if wall_sign.is_none() {
            draw_sign(
                vec2(21.0 * TILE, self.street.y + self.street.h - 0.35 * TILE),
                false,
            );
        }
        crate::profile::mark("world.sign");
        weather.draw_rain(self.street, t);
        Snowfall::from_look(&look).draw(self.street, t);
        draw_falling_leaves(self.street, look.leaves * 0.7, 0.25 + weather.wind, t);
        inw::draw_fog_haze(self.street, fog, t);
        inw::draw_street_flash(self.street, flash);
        crate::profile::mark("world.street_weather");
        // the door's light on the station side's wet cobbles (before the people out there)
        if let Some(d) = self.door_x.filter(|_| self.door_above) {
            let wet = weather.intensity.min(1.0).max(look.wet * 0.7).max(0.3);
            let cafe = if blackout { 0.2 } else { level };
            let walk = Rect::new(0.0, -2.95 * TILE, self.size.0 as f32 * TILE, 1.45 * TILE);
            draw_door_reflection_above(walk, d, wet, weather.intensity, cafe, &look, t);
        }
        // people out on the station side (above the back wall: the sidewalk, the road, the
        // platform) go behind the café's walls — coming in, they pass the door in the back
        // wall and step out of the doorway
        {
            let mut oq = RenderQueue::new();
            for ((v, look), pose) in people.iter().zip(&looks).zip(&poses) {
                if pose.feet.y >= OUTSIDE_FEET {
                    continue;
                }
                if Some(v.agent) == selected {
                    oq.push_selection(pose);
                }
                let life = Life {
                    act: self.life_t,
                    ..Life::plain(t)
                };
                oq.push_person_life(look, *pose, Expression::Neutral, life);
                self.push_weather_on(&mut oq, v, look, pose, sky, true, trail_now, t);
                // a to-go cup carried off up the sidewalk
                if v.to_go && v.holding.is_some() {
                    let feet = pose.feet;
                    let side = match pose.facing {
                        Facing::Left => -11.0,
                        Facing::Right => 11.0,
                        _ => 12.0,
                    };
                    let at = feet + vec2(side, -24.0);
                    oq.push_custom(feet.y + 0.03, move || draw_paper_cup(at, 1.3));
                }
            }
            if let Some(p) = cs {
                for a in &p.actors {
                    let pose = a.pose(t);
                    if a.gone || a.alpha <= 0.01 || pose.feet.y >= OUTSIDE_FEET {
                        continue;
                    }
                    push_actor(&mut oq, a, pose, t);
                }
            }
            // «A gift to the town» on the sidewalk by the door: the bench, the book box and,
            // over everything out there, the awning
            if let Some(d) = self.door_x.filter(|_| self.door_above)
                && vis.restore.town()
            {
                let art = vis.restore;
                let sp = restore::TownSpots::new(d);
                let lit = if blackout { 0.0 } else { level.clamp(0.3, 1.0) };
                oq.push_custom(-1.0e6, move || restore::draw_town_pools(sp, art, lit));
                // (the bench and the book box stand against the wall, on the row people
                // walk and wait on to the door: sorted a little behind their feet, so whoever
                // passes or waits there is drawn in front of them, not wading through them;
                // the awning sorts by its posts out on the sidewalk, not over everyone)
                let b = sp.bench;
                oq.push_custom(b.y - restore::TOWN_SORT_BACK, move || {
                    restore::draw_town_bench(b, art.bench)
                });
                let bb = sp.book_box;
                oq.push_custom(bb.y - restore::TOWN_SORT_BACK, move || {
                    restore::draw_town_book_box(bb, art.book_box, lit, t)
                });
                let (x0, x1, y) = sp.awning;
                oq.push_custom(restore::awning_post_y(y), move || {
                    restore::draw_town_awning(x0, x1, y, art.awning, lit, t)
                });
            }
            oq.flush();
        }
        crate::profile::mark("world.outside_people");
        if let Some(st) = &self.statics {
            st.draw();
        }
        crate::profile::mark("world.statics");
        if let Some(sign) = wall_sign {
            draw_sign(sign, true);
        }
        for g in &self.glass {
            weather.draw_window_rain(*g, t);
            draw_window_season(*g, &look, t);
            inw::draw_window_fog(*g, fog);
            inw::draw_window_mist(*g, mist, t);
            inw::draw_window_flash(*g, flash);
            crate::render::fireworks::draw_window_fireworks(*g, fw_col, fw_k);
        }
        // «Lida's café, restored»: the back wall's photos and clock, the window frames
        let art = vis.restore;
        if art.any() {
            for g in &self.glass {
                restore::draw_window_restore(*g, art.windows);
            }
            if let Some(at) = self.wall_spots.0 {
                restore::draw_station_photos(at, art.photos);
            }
            if let Some(at) = self.wall_spots.1 {
                let now = world.clock();
                let sweep = (world.tick_count() % sim::TICKS_PER_MINUTE) as f32
                    / sim::TICKS_PER_MINUTE as f32;
                restore::draw_platform_clock(at, art.clock, now.hour(), now.minute(), sweep);
            }
        }
        // (the window goes dark once Šindelář has the lamp in his arms)
        let lamp_window = window_lamp
            .filter(|_| !cs.is_some_and(|c| c.scene.window_lamp_gone))
            .and_then(|(o, _, k)| lamp_window(&self.glass, o).map(|w| (w, k)));
        if sold {
            if let Some(win) = promo_window.filter(|_| sold_lit) {
                draw_ad_screen(win, t);
            }
        } else if let Some((win, k)) = lamp_window {
            draw_window_lamp_glass(win, k, t);
        }
        if vis.fairy
            && let Some(f) = &self.fairy
        {
            f.draw(1.0, t);
        }
        // grandma's garlands over the windows (right after the static walls)
        if look.festive > 0.01
            && let Some((win, _)) = &self.garlands
        {
            win.draw(vis.garlands, t);
        }
        crate::profile::mark("world.windows_decor");
        // dirt blots on the hall floor (mop them with a swipe), and the shine where she mopped
        if cs.is_none() {
            // (after Silvestr's midnight they're paper streamers and confetti, till swept)
            let confetti = world.confetti_on_floor(content);
            for (x, y) in world.dirt_spots() {
                let c = vec2(x as f32 + 0.5, y as f32 + 0.55) * TILE;
                if confetti {
                    draw_confetti_blot(c, x * 31 + y * 17);
                } else {
                    draw_dirt_blot(c, x * 31 + y * 17);
                }
                // colour-blind friendly: a dashed "mop here" ring (shape, not only a tint)
                if crate::render::marker_shapes() {
                    dashed_ellipse(c, 24.0, 10.5, Color::new(0.88, 0.88, 1.0, 0.55));
                }
            }
            for (tile, t0) in &self.shine {
                let age = t - t0;
                if (0.0..1.4).contains(&age) {
                    let c = vec2(tile.0 as f32 + 0.5, tile.1 as f32 + 0.55) * TILE;
                    let k = age / 1.4;
                    draw_ellipse(
                        c.x,
                        c.y,
                        22.0 + 8.0 * k,
                        9.0 + 3.0 * k,
                        0.0,
                        alpha(pal::INDIGO_GLOW, 0.22 * (1.0 - k)),
                    );
                }
            }
        }
        // wet (or slushy) footprints in from the door, drying
        for (p, k) in self.trail.prints(trail_now) {
            inw::draw_footprint(p.pos, p.dir, k, p.snow);
        }
        crate::profile::mark("world.dirt");
        // the sidewalk: wet reflections of the lamps and the door, puddles, rain rings
        if let Some(r) = self.sidewalk {
            let wet = weather.intensity.min(1.0).max(look.wet * 0.7).max(0.3);
            let cafe = if blackout { 0.2 } else { level };
            let town = if blackout { 0.0 } else { 1.0 - city_dark };
            draw_sidewalk_live(r, self.door_x, wet, weather.intensity, town, cafe, &look, t);
        }
        // rain over an old save's sidewalk in front of the door (below the café; the station
        // side's sidewalk is the street's, above)
        if self.street_below() {
            let walk = Rect::new(
                -TILE,
                self.indoor_rows() as f32 * TILE,
                ms.x + 2.0 * TILE,
                2.0 * TILE,
            );
            weather.draw_rain(walk, t + 3.1);
            Snowfall::from_look(&look).draw(walk, t + 1.7);
        }

        crate::profile::mark("world.sidewalk");
        // furniture
        let placed = world.furniture();
        let views = world.furniture_views(content);
        let mut pieces: Vec<(String, Vec2, (u8, u8), FurnitureState)> =
            Vec::with_capacity(placed.len());
        let sprites: Vec<String> = placed
            .iter()
            .map(|p| {
                content
                    .furniture_def(&p.def)
                    .map(|d| d.sprite.clone())
                    .unwrap_or_else(|| p.def.clone())
            })
            .collect();
        let joins = crate::render::counter_joins(
            &sprites
                .iter()
                .zip(&views)
                .zip(placed)
                .filter(|(_, p)| !self.hidden_furniture.contains(&p.uid))
                .map(|((s, v), _)| (s.as_str(), v.tile, (v.size.0 as u8, v.size.1 as u8)))
                .collect::<Vec<_>>(),
        );
        let mut joins = joins.into_iter();
        let lamp_taken = cs.is_some_and(|c| c.scene.window_lamp_gone);
        for (p, v) in placed.iter().zip(&views) {
            if self.hidden_furniture.contains(&p.uid) {
                continue;
            }
            // Šindelář took grandma's lamp out of the window
            if lamp_taken && window_lamp.is_some_and(|w| w.1 == p.uid) {
                let _ = joins.next();
                continue;
            }
            let joins = joins.next().unwrap_or(0);
            let sprite = content
                .furniture_def(&p.def)
                .map(|d| d.sprite.clone())
                .unwrap_or_else(|| p.def.clone());
            let origin = vec2(v.tile.0 as f32, v.tile.1 as f32) * TILE;
            let active = match window_lamp {
                // the window lamp: on its battery in a power cut, as the scene stages it
                Some((_, uid, k)) if uid == p.uid => k > 0.5,
                _ => v.active && lamp_k(&sprite, origin) > 0.5,
            };
            let st = FurnitureState {
                active,
                dirty: v.dirty,
                t,
                facing: wv::facing(v.facing),
                joins,
            };
            pieces.push((sprite, origin, (v.size.0 as u8, v.size.1 as u8), st));
        }
        // the bar's own pendant lamps: a warm row over the counter (part of the café, not
        // buildable furniture), lit whenever the power is on
        if let Some((x0, x1, front)) = counter {
            let row = ((front + 8.0) / TILE).floor() - 1.0;
            for x in bar_pendant_columns(x0, x1) {
                let origin = vec2(x, row * TILE);
                let st = FurnitureState {
                    active: !blackout && lamp_k("pendant_lamp", origin) > 0.5,
                    t,
                    ..Default::default()
                };
                pieces.push(("pendant_lamp".to_string(), origin, (1, 1), st));
            }
        }
        // how warm each seated guest's order still is (sim steps since it came)
        let steps = self.sim_steps;
        let mut seen_orders = Vec::new();
        for v in people {
            if let (AgentRef::Guest(id), Some(item), sim::Pose::Sit) = (v.agent, &v.holding, v.pose)
            {
                seen_orders.push(id);
                let e = self
                    .order_since
                    .entry(id)
                    .or_insert_with(|| (item.clone(), steps));
                if e.0 != *item {
                    *e = (item.clone(), steps);
                }
            }
        }
        self.order_since.retain(|id, _| seen_orders.contains(id));
        let heat_of = |id: u32| {
            self.order_since.get(&id).map_or(1.0, |(_, since)| {
                let minutes = steps.saturating_sub(*since) as f32 / sim::TICKS_PER_MINUTE as f32;
                (1.0 - minutes / COOL_MINUTES).clamp(0.0, 1.0)
            })
        };

        // tiles under a table (a seated guest's cup goes on the table in front of them)
        let table_tiles: std::collections::HashSet<(i32, i32)> = world
            .furniture()
            .iter()
            .filter_map(|p| {
                let d = content.furniture_def(&p.def)?;
                d.has_tag("table")
                    .then(|| sim::grid::footprint(d, p.x, p.y, p.rot))
            })
            .flatten()
            .collect();
        let mut q = RenderQueue::new();
        for (sprite, origin, size, st) in &pieces {
            // a pendant lamp hangs over everything: one whose shade would sit on the
            // house-drink board's chalk (its name, its price) is left out there (not in
            // build mode: see `shade_free`)
            if sprite == "pendant_lamp" && covers_board(*origin, &self.shade_free) {
                continue;
            }
            q.push_furniture(sprite, *origin, *size, *st);
        }
        // the appliances' evening (v0.2): the warm lamp, the pot, the cake, the milk, the bag
        for (o, size, look) in super::hands_view::appliance_looks(world, content) {
            q.push_custom(crate::render::appliance_sort_key(o, size), move || {
                crate::render::draw_appliance_state(o, size, &look, t)
            });
        }
        for (pos, m, k) in &self.low_walls {
            q.push_wall(*pos, *m, *k);
        }
        if art.any() {
            self.push_restore_props(&mut q, world, &pieces, art, t);
        }
        for ((v, look), pose) in people.iter().zip(&looks).zip(&poses) {
            // (out on the station side: drawn behind the walls, above)
            if pose.feet.y < OUTSIDE_FEET {
                continue;
            }
            if Some(v.agent) == selected {
                q.push_selection(pose);
            } else if cs.is_none() && is_karolina(v) {
                let feet = pose.feet;
                q.push_custom(person_sort_key(pose) - 0.01, move || draw_owner_mark(feet));
            }
            // a seated guest's order on the table (where it stands, what it is) — the guest
            // reaches for it now and then (profile sitters), see `render::seat_gesture`
            let seated_order = (v.pose == sim::Pose::Sit)
                .then(|| seated_order(v, pose, &table_tiles))
                .flatten();
            let guest = matches!(v.agent, AgentRef::Guest(_));
            let served = match v.agent {
                AgentRef::Guest(id) => self.served.get(&id).copied(),
                AgentRef::Staff(_) => None,
            };
            let glyph = v
                .holding
                .as_deref()
                .map(|m| served.map_or_else(|| super::hands::cup_of(content, m), |s| s.0));
            let heat = match v.agent {
                AgentRef::Guest(id) => heat_of(id),
                AgentRef::Staff(_) => 1.0,
            };
            let order = match (seated_order, glyph) {
                (Some(SeatedOrder::Table { at, .. }), Some(g)) if guest => Some(TableOrder {
                    // (Karolina's bigger cups stand a little lower, see below)
                    at: at + vec2(0.0, if served.is_some() { 6.0 } else { 0.0 }),
                    kind: match g {
                        CupGlyph::Pastry | CupGlyph::Plate => OrderKind::Food { spoon: false },
                        CupGlyph::Soup => OrderKind::Food { spoon: true },
                        _ => OrderKind::Drink {
                            heat: if g.steams() { heat } else { 0.0 },
                            glyph: served.map(|s| s.0),
                        },
                    },
                }),
                _ => None,
            };
            // (profile sitters only; the quiet guy's table holds his laptop, not a cup)
            let order = order.filter(|_| {
                matches!(pose.facing, Facing::Left | Facing::Right)
                    && v.look.preset.as_deref() != Some("anwar")
            });
            let life = Life {
                act: life_t,
                order,
                glances: guest && v.pose == sim::Pose::Sit,
                pastime: seat_pastime(v, late),
            };
            let gest = (v.pose == sim::Pose::Sit)
                .then(|| seat_gesture(life_t, look.phase, order.is_some(), life.glances));
            let cup_in_hand = gest.is_some_and(|g| g.in_hand)
                && matches!(order.map(|o| o.kind), Some(OrderKind::Drink { .. }));
            q.push_person_life(look, *pose, live_expression(world, v), life);
            self.push_weather_on(&mut q, v, look, pose, sky, false, trail_now, t);
            // to go (no free seat): the paper cup in hand once served; while they wait, a
            // small paper cup over their head says what they are waiting for
            if v.to_go && v.pose != sim::Pose::Sit {
                let feet = pose.feet;
                if v.holding.is_some() {
                    let side = match pose.facing {
                        Facing::Left => -11.0,
                        Facing::Right => 11.0,
                        _ => 12.0,
                    };
                    let at = feet + vec2(side, -24.0);
                    q.push_custom(feet.y + 0.03, move || draw_paper_cup(at, 1.3));
                } else {
                    // a small round badge beside the head (the "!" keeps the top)
                    let bob = (t * 2.2 + feet.x * 0.05).sin() * 1.2;
                    let at = feet + vec2(17.0, -58.0 + bob);
                    q.push_custom(feet.y + 0.03, move || {
                        draw_circle(at.x, at.y - 7.0, 11.0, Color::new(0.16, 0.12, 0.24, 0.55));
                        draw_circle(at.x, at.y - 7.0, 9.5, Color::new(1.0, 0.97, 0.92, 0.92));
                        draw_paper_cup(at + vec2(0.0, -0.5), 1.25);
                    });
                }
            }
            // props: a cup in front of seated guests, the laptop of the quiet guy
            match seated_order {
                Some(SeatedOrder::InHand(at)) if v.holding.is_some() => {
                    // (a sofa facing away from its table: the cup stays in hand)
                    let phase = pose.feet.x * 0.03;
                    q.push_custom(person_sort_key(pose) + 0.02, move || {
                        draw_cup_ex(at, 0.75, t + phase, heat)
                    });
                }
                Some(SeatedOrder::Table { table, seat, at }) => {
                    let key = table.y * TILE + TILE;
                    let f = pose.facing;
                    if v.look.preset.as_deref() == Some("anwar") {
                        let side = if f == Facing::Left { 0.58 } else { 0.42 };
                        let lap = (table + vec2(side, 0.5)) * TILE - vec2(0.0, 24.0);
                        q.push_custom(key + 0.01, move || draw_laptop(lap, f, t));
                    } else if let Some(g) = glyph.filter(|_| !cup_in_hand) {
                        let phase = (seat.0 * 7 + seat.1 * 3) as f32;
                        let hot = if g.steams() { heat } else { 0.0 };
                        // Karolina's own cups show their glyph (and the latte art); the food
                        // the helpers bring shows its plate / bowl, their drinks the café cup
                        let art = served.and_then(|s| s.1);
                        if served.is_some()
                            || matches!(g, CupGlyph::Pastry | CupGlyph::Plate | CupGlyph::Soup)
                        {
                            q.push_custom(key + 0.02, move || {
                                draw_served_cup_ex(at + vec2(0.0, 6.0), g, art, t + phase, hot)
                            });
                        } else {
                            q.push_custom(key + 0.02, move || {
                                draw_cup_ex(at, 0.85, t + phase, hot)
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        // the helpers' pastime props (a cup and cloth, a broom, a glass of water…)
        if cs.is_none() {
            super::staff_life_view::push_props(world, people, &mut q, life_t);
        }
        // the scene's own actors
        let actor_poses: Vec<PersonPose> = cs
            .map(|p| p.actors.iter().map(|a| a.pose(t)).collect())
            .unwrap_or_default();
        if let Some(p) = cs {
            for (a, pose) in p.actors.iter().zip(&actor_poses) {
                if a.gone || a.alpha <= 0.01 || pose.feet.y < OUTSIDE_FEET {
                    continue;
                }
                push_actor(&mut q, a, *pose, t);
            }
        }
        // roof leaks: a bucket under the drip
        let buckets: Vec<(Vec2, FurnitureState)> = world
            .bucket_tiles()
            .into_iter()
            .map(|(x, y)| {
                let st = FurnitureState {
                    active: true,
                    dirty: 0.5,
                    t,
                    ..Default::default()
                };
                (vec2(x as f32, y as f32) * TILE, st)
            })
            .collect();
        for (o, st) in &buckets {
            q.push_furniture("bucket", *o, (1, 1), *st);
        }
        // grandma's tip jar beside the register (glows with the rush rhythm)
        if cs.is_none()
            && let Some(reg) = world.furniture().iter().find(|p| {
                content
                    .furniture_def(&p.def)
                    .is_some_and(|d| d.has_tag("register"))
            })
        {
            let at = vec2(reg.x as f32 * TILE - 10.0, reg.y as f32 * TILE + 34.0);
            let fill = (world.tonight().tips as f32 / 800.0).clamp(0.05, 1.0);
            let rhythm = (world.rhythm() as f32 / 5.0).clamp(0.0, 1.0);
            q.push_custom(reg.y as f32 * TILE + TILE + 0.5, move || {
                draw_tip_jar(at, fill, rhythm, t)
            });
        }
        // the season on the counter: the spruce garland, the Advent wreath, grandma's box
        if let Some((x0, x1, front)) = counter {
            if look.festive > 0.01
                && let Some((_, cg)) = &self.garlands
            {
                let cg = cg.clone();
                let p = vis.garlands;
                q.push_custom(front + 8.0 + 0.6, move || cg.draw(p, t));
            }
            if let Some(lit) = vis.wreath {
                let at = vec2(x0 + (x1 - x0) * 0.28, front - 52.0);
                q.push_custom(front + 8.0 + 0.7, move || draw_advent_wreath(at, lit, t));
            }
            let boxed = cs.is_none()
                && world
                    .active_moments()
                    .iter()
                    .any(|m| m.id == "m_hang_garlands")
                && vis.garlands < 0.05;
            if boxed {
                let o = vec2(x0 + (x1 - x0) * 0.45, front - TILE);
                let st = FurnitureState {
                    active: true,
                    t,
                    ..Default::default()
                };
                q.push_custom(front + 8.0 + 0.8, move || {
                    draw_furniture("garland_box", o, (1, 1), &st)
                });
            }
        }
        // the station cat
        if cs.is_none()
            && let Some(cat) = fx::cat_at(world, content, self.cat_feet, t)
        {
            // on a radiator's cat bed it lies on top: drawn after the radiator
            let key = fx::cat_sort_key(world, content, &cat);
            q.push_custom(key, move || fx::draw_the_cat(cat, t));
        }
        // blackout candles: lit table by table once Karolina lights them; on a special night
        // (Štědrý večer) a candle stands on every table all night
        let special_candles = world.phase() == sim::Phase::Night
            && world
                .special_night(content)
                .is_some_and(|n| n.visuals.candles);
        let candles: Vec<(Vec2, f32)> = if world.candles_lit() || special_candles {
            // lit one by one only when the scene watched them being lit (and not in calm
            // motion); otherwise already burning
            let since = *self.candles_since.get_or_insert_with(|| {
                candles_lit_from(self.candles_seen_out, crate::ui::motion::calm(), t)
            });
            pieces
                .iter()
                .filter_map(|(sprite, origin, size, _)| table_candle_anchor(sprite, *origin, *size))
                .enumerate()
                .map(|(i, a)| (a, t - since - i as f32 * 0.45))
                .collect()
        } else {
            self.candles_since = None;
            self.candles_seen_out = true;
            Vec::new()
        };
        for (a, age) in &candles {
            let (a, age) = (*a, *age);
            if age > 0.0 {
                q.push_custom(a.y + 70.0, move || draw_candle_lighting(a, age, t));
            }
        }
        extra(&mut q);
        crate::profile::mark("world.queue_build");
        q.flush();
        crate::profile::mark("world.queue_draw");

        // light
        let ambient = if blackout {
            ambient_blackout()
        } else {
            let p = if world.phase() == sim::Phase::Day {
                // a cutscene before the first night plays in the evening, not at noon
                if cs.is_some() { 0.15 } else { 0.02 }
            } else {
                world.night_progress().clamp(0.0, 1.0)
            };
            mix(ambient_blackout(), ambient_for(p), level)
        };
        // moment markers (world anchors; drawn after the light, their glow goes in it)
        self.markers = if cs.is_none() && world.phase() == sim::Phase::Night {
            fx::moment_markers(
                world,
                content,
                people,
                &mut self.marker_born,
                self.hover_moment.as_deref(),
                t,
                self.sec_per_minute,
            )
        } else {
            Vec::new()
        };
        let room = self.cafe_px();
        let p_light = crate::profile::span(crate::profile::Sec::Lighting);
        let lighting = self.lighting.as_mut().expect("created above");
        lighting.coziness = if cs.is_some() { 0.6 } else { vis.coziness };
        lighting.begin(cam, ambient);
        lighting.set_time(t);
        lighting.window_rain = weather.intensity;
        lighting.add_window_light(if blackout { 0.55 } else { 0.35 + 0.65 * level } + 2.2 * flash);
        lighting.add_window_tint(fw_col, fw_k);
        for r in &self.steady_light {
            lighting.add_steady(*r, 0.85);
        }
        if !blackout {
            // a soft warm fill over the whole interior: the café reads as a lit room against
            // the night street, the corners are dim but never murky
            let fill = alpha(INTERIOR_FILL, interior_fill_strength(ambient) * level);
            lighting.add_quad(
                [vec2(0.0, 0.0), vec2(room.x, 0.0), room, vec2(0.0, room.y)],
                [fill; 4],
            );
            // the back of the bar: a warm wash over the work area behind the counter
            if let Some((x0, x1, front)) = counter {
                let depth = (room.y - front).max(TILE);
                let mut x = x0 + TILE;
                while x < x1 {
                    lighting.add_light(Light::new(
                        vec2(x, front + depth * 0.45),
                        2.6 * TILE,
                        pal::AMBER,
                        0.24 * interior_fill_strength(ambient) / INTERIOR_FILL_STRENGTH * level,
                    ));
                    x += 2.5 * TILE;
                }
            }
        }
        if art.windows == restore::Stage::Done && !blackout {
            // the mended windows: a warmer light on the sills and the tables below them
            for g in &self.glass {
                lighting.add_light(Light::new(
                    vec2(g.center().x, g.bottom() + 24.0),
                    1.3 * TILE,
                    pal::AMBER,
                    0.22 * level,
                ));
            }
        }
        lighting.train_sweep(train_p, self.street);
        for (i, (sprite, origin, size, st)) in pieces.iter().enumerate() {
            let k = lamp_k(sprite, *origin);
            for mut l in furniture_lights(sprite, *origin, *size, st) {
                // switching on: a short warm flicker
                if k < 1.0 {
                    l.intensity *= k * (0.75 + 0.25 * (t * 41.0 + i as f32).sin().abs());
                }
                lighting.add_light(l);
            }
        }
        if !blackout {
            let town = 1.0 - city_dark;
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
                    0.7 * town,
                )
                .flicker(if sold { 0.0 } else { 0.1 }),
            );
        }
        if let Some(r) = self.sidewalk {
            let cafe = if blackout { 0.2 } else { level };
            let town = if blackout { 0.0 } else { 1.0 - city_dark };
            for l in sidewalk_lights(r, self.door_x, town, cafe) {
                lighting.add_light(l);
            }
        }
        // the door in the back wall: its warm pool on the station side's sidewalk
        if let Some(d) = self.door_x.filter(|_| self.door_above) {
            let cafe = if blackout { 0.2 } else { level };
            if let Some(l) = door_light(d, -1.9 * TILE, cafe) {
                lighting.add_light(l);
            }
            // the town's gift: the awning's bulbs and the book box's lamp
            if !blackout {
                for l in restore::town_lights(restore::TownSpots::new(d), vis.restore) {
                    lighting.add_light(l);
                }
            }
        }
        let spill = if sold {
            promo_window.filter(|_| sold_lit).map(|w| (w, 1.0))
        } else {
            lamp_window
        };
        if let Some((win, k)) = spill {
            for l in window_spill_lights(win, self.street.y + self.street.h, !sold, k) {
                lighting.add_light(l);
            }
        }
        if look.festive > 0.01
            && let Some((win, cg)) = &self.garlands
        {
            for l in win
                .lights(vis.garlands)
                .into_iter()
                .chain(cg.lights(vis.garlands))
            {
                lighting.add_light(l);
            }
        }
        if vis.fairy
            && let Some(f) = &self.fairy
        {
            for l in f.lights(1.0) {
                lighting.add_light(l);
            }
        }
        if let (Some(lit), Some((x0, x1, front))) = (vis.wreath, counter) {
            let at = vec2(x0 + (x1 - x0) * 0.28, front - 52.0);
            for l in advent_wreath_lights(at, lit) {
                lighting.add_light(l);
            }
        }
        for (a, age) in &candles {
            if *age > 0.0 {
                lighting.add_light(candle_lighting_light(*a, *age));
            }
        }
        for (_, m) in &self.markers {
            lighting.add_light(moment_marker_light(m, t));
        }
        for (v, pose) in people.iter().zip(&poses) {
            if blackout && v.pose == sim::Pose::Sit {
                lighting.add_light(Light::phone(pose.feet - vec2(0.0, 40.0)));
            }
            if Some(v.agent) == selected {
                lighting.add_light(Light::new(pose.feet, 0.8 * TILE, pal::INDIGO_GLOW, 0.5));
            } else if cs.is_none() && is_karolina(v) {
                // her floor mark keeps a little light of its own deep in the night
                lighting.add_light(Light::new(pose.feet, 0.6 * TILE, pal::LAVENDER_RIM, 0.28));
            }
            // a guest's phone screen lights the face over it (the blackout's own phones above)
            if !blackout && seat_pastime(v, late) == SeatPastime::Phone {
                let fwd = match pose.facing {
                    Facing::Left => -8.0,
                    Facing::Right => 8.0,
                    _ => 0.0,
                };
                lighting.add_light(Light::new(
                    pose.feet + vec2(fwd, -48.0),
                    0.55 * TILE,
                    PHONE_GLOW,
                    0.45,
                ));
            }
            if v.look.preset.as_deref() == Some("anwar")
                && v.pose == sim::Pose::Sit
                && let Some((sx, sy)) = v.seat_tile
            {
                let dx = if pose.facing == Facing::Left {
                    -1.0
                } else {
                    1.0
                };
                lighting.add_light(Light::phone(
                    vec2(sx as f32 + dx + 0.5, sy as f32 + 0.5) * TILE - vec2(0.0, 34.0),
                ));
            }
        }
        if let Some(p) = cs {
            for (a, pose) in p.actors.iter().zip(&actor_poses) {
                if a.gone {
                    continue;
                }
                if a.carry_lamp {
                    lighting.add_light(Light::new(
                        pose.feet - vec2(0.0, 1.3 * TILE),
                        2.4 * TILE,
                        pal::AMBER,
                        0.9,
                    ));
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
        }
        crate::profile::mark("world.light_collect");
        lighting.apply();
        drop(p_light);
        crate::profile::mark("world.light_apply");
        lighting.draw_dust_motes(t);
        // a special night's fireworks over the platform side, and their light on it
        crate::render::fireworks::draw_street_fireworks(self.street, fw_col, fw_k);
        crate::render::fireworks::draw_fireworks(fw_sky, fireworks, t);
        if look.festive > 0.01
            && let Some((win, cg)) = &self.garlands
        {
            win.draw_glow(vis.garlands, t);
            cg.draw_glow(vis.garlands, t);
        }
        if vis.fairy
            && let Some(f) = &self.fairy
        {
            f.draw_glow(1.0, t);
        }
        // the town's gift: its bulbs and the book box's lamp
        if vis.restore.town()
            && !blackout
            && let Some(d) = self.door_x.filter(|_| self.door_above)
        {
            restore::draw_town_glow(
                restore::TownSpots::new(d),
                vis.restore,
                level.clamp(0.3, 1.0),
                t,
            );
        }
        // breath puffs for people out on the cold pavement
        if look.breath > 0.01 {
            for ((v, lk), pose) in people.iter().zip(&looks).zip(&poses) {
                if self.outdoors(v.feet.1) {
                    draw_breath(lk, pose, t, look.breath);
                }
            }
        }
        if self.street_below() {
            draw_falling_leaves(
                Rect::new(
                    -TILE,
                    self.indoor_rows() as f32 * TILE - 0.4 * TILE,
                    ms.x + 2.0 * TILE,
                    2.4 * TILE,
                ),
                look.leaves * 0.6,
                0.2,
                t + 4.0,
            );
        }

        crate::profile::mark("world.post_light");
        // hover ring + emotes on top of the light (not in cutscenes)
        if cs.is_some() {
            crate::render::draw::set_detail_scale(f32::INFINITY);
            crate::render::set_pavement_bake(None);
            self.people = all_people;
            return;
        }
        if let Some(w) = self.cozy_hint {
            fx::draw_cozy_hints(world, content, w, t);
        }
        for (_, m) in &self.markers {
            draw_moment_marker(m, t);
        }
        for ((v, look), pose) in people.iter().zip(&looks).zip(&poses) {
            if Some(v.agent) == hovered && Some(v.agent) != selected {
                draw_actor_highlight(pose.feet, t);
            }
            if let Some((e, start)) = self.emote_started.get(&akey(v.agent)) {
                let age = (t - start).max(0.0);
                draw_emote_ex(emote_anchor(look, pose), *e, age, t);
            }
        }
        crate::profile::mark("world.markers_emotes");
        crate::render::draw::set_detail_scale(f32::INFINITY);
        crate::render::set_pavement_bake(None);
        self.people = all_people;
    }

    /// What is under the world point `p` (people first, then furniture, then the tile).
    /// «Lida's café, restored» in the y-sorted queue: the craftsman's ladders, the floor
    /// sander, the dust sheet; the restored brass and jukebox over their pieces.
    fn push_restore_props(
        &self,
        q: &mut RenderQueue,
        world: &World,
        pieces: &[(String, Vec2, (u8, u8), FurnitureState)],
        art: restore::RestoreArt,
        t: f32,
    ) {
        use restore::Stage;
        // a ladder below a wall spot being worked on (feet on the first floor row)
        let ladder = |q: &mut RenderQueue, at: Option<Vec2>, stage: Stage, dx: f32| {
            if stage == Stage::Work
                && let Some(at) = at
            {
                let feet = vec2(at.x + dx, 1.62 * TILE);
                q.push_custom(feet.y, move || restore::draw_ladder(feet));
            }
        };
        ladder(q, self.wall_spots.0, art.photos, 26.0);
        ladder(q, self.wall_spots.1, art.clock, 22.0);
        if art.windows == Stage::Work
            && let Some(g) = self.glass.get(self.glass.len() / 2)
        {
            let feet = vec2(g.center().x + 10.0, 1.62 * TILE);
            q.push_custom(feet.y, move || restore::draw_ladder(feet));
        }
        if art.parquet == Stage::Work
            && let Some((x, y)) = fx::free_hall_tile(world.grid())
        {
            let feet = vec2((x as f32 + 0.6) * TILE, (y as f32 + 0.75) * TILE);
            // sanded patches only on bare hall floor (QA 2026-12-17: one lay under a chair)
            let g = world.grid();
            let bare = |&(tx, ty): &(i32, i32)| {
                g.tile(tx, ty)
                    .is_some_and(|t| t.kind == sim::TileKind::Floor && t.room == sim::Room::Hall)
                    && g.walkable(tx, ty)
                    && !g.is_seat(tx, ty)
                    && g.object_at(tx, ty).is_none()
            };
            let tiles: Vec<(i32, i32)> =
                [(x - 2, y), (x + 1, y + 1), (x - 1, y - 2), (x + 3, y - 1)]
                    .into_iter()
                    .filter(bare)
                    .collect();
            q.push_custom(-90_000.0, move || {
                for (i, (tx, ty)) in tiles.iter().enumerate() {
                    restore::draw_sanded_patch(vec2(*tx as f32, *ty as f32), i as u32 * 13 + 5);
                }
            });
            q.push_custom(feet.y, move || restore::draw_floor_sander(feet, t));
        }
        for (sprite, origin, size, st) in pieces {
            let (o, w, d) = (*origin, size.0 as f32 * TILE, size.1 as f32 * TILE);
            let key = furniture_sort_key(sprite, o, *size) + 0.01;
            match (sprite.as_str(), art.brass, art.jukebox) {
                ("coffee_machine", Stage::Done, _) => {
                    q.push_custom(key, move || restore::draw_brass(o, w, d, t))
                }
                ("coffee_machine", Stage::Work, _) => {
                    q.push_custom(key, move || restore::draw_polish_kit(o, w, d))
                }
                ("jukebox", _, Stage::Done) => {
                    let on = st.active;
                    q.push_custom(key, move || restore::draw_jukebox_restored(o, w, d, t, on))
                }
                ("jukebox", _, Stage::Work) => {
                    q.push_custom(key, move || restore::draw_dust_sheet(o, w, d, 78.0))
                }
                _ => {}
            }
        }
    }

    /// What the weather left on a person (`indoor_weather`): a guest's umbrella — open over
    /// the head out in the rain, closed and dripping in hand or leaning by the chair inside —
    /// and snow on the shoulders, melting once they're in.
    #[allow(clippy::too_many_arguments)]
    fn push_weather_on(
        &self,
        q: &mut RenderQueue,
        v: &AgentView,
        look: &PersonLook,
        pose: &PersonPose,
        sky: crate::content::Weather,
        outside: bool,
        now: f32,
        t: f32,
    ) {
        let key = akey(v.agent);
        let feet = pose.feet;
        let k = look.height;
        let sort = person_sort_key(pose);
        let seed = key.1.wrapping_mul(2_654_435_761) ^ key.0 as u32;
        let walking = matches!(pose.pose, Pose::Walk | Pose::Carry);
        let bob = if walking {
            let ph = (self.life_t + look.phase * 3.0) * std::f32::consts::TAU * 1.7;
            ph.sin().abs() * 1.6
        } else {
            0.0
        };
        // snow: full on whoever is out in it, melting off those who came in
        let snow = if outside && sky == crate::content::Weather::Snow {
            1.0
        } else {
            self.trail.snow_on(key, now)
        };
        if snow > 0.02 {
            let (f, p, h) = (pose.facing, pose.pose, look.height);
            q.push_custom(sort + 0.015, move || {
                inw::draw_snow_dusting(feet, f, p, h, bob, snow, seed)
            });
        }
        let AgentRef::Guest(id) = v.agent else {
            return;
        };
        if !super::indoor_weather::carries_umbrella(id)
            || !(sky.is_wet() || self.trail.came_in_wet(key))
        {
            return;
        }
        let col = inw::umbrella_color(seed);
        if outside {
            if sky.is_wet() {
                let head = emote_anchor(look, pose) + vec2(0.0, 6.0 * k);
                let side = if pose.facing == Facing::Left {
                    -1.0
                } else {
                    1.0
                };
                let hand = feet + vec2(side * 7.0, -36.0) * k;
                q.push_custom(sort + 0.02, move || {
                    inw::draw_open_umbrella(head, hand, col, t, seed)
                });
            }
            return;
        }
        let drip = self.trail.drip(key, now);
        if let Some((sx, sy)) = v.seat_tile.filter(|_| pose.pose == Pose::Sit) {
            // leaning on the chair, on the side away from the table
            let c = vec2(sx as f32 + 0.5, sy as f32 + 0.5) * TILE;
            let side = match pose.facing {
                Facing::Right => -1.0,
                Facing::Left => 1.0,
                _ => {
                    if seed.is_multiple_of(2) {
                        1.0
                    } else {
                        -1.0
                    }
                }
            };
            let tip = c + vec2(side * 0.44 * TILE, 0.36 * TILE);
            let top = tip + vec2(-side * 6.0, -36.0);
            q.push_custom(sort - 0.01, move || {
                inw::draw_furled_umbrella(top, tip, col, drip, t, seed)
            });
        } else {
            // in hand like a walking stick
            let side = match pose.facing {
                Facing::Left => -1.0,
                Facing::Up => -1.0,
                _ => 1.0,
            };
            let top = feet + vec2(side * 10.0, -27.0 + bob) * k;
            let tip = feet + vec2(side * 14.0, -1.0);
            let key = if pose.facing == Facing::Up {
                sort - 0.01
            } else {
                sort + 0.012
            };
            q.push_custom(key, move || {
                inw::draw_furled_umbrella(top, tip, col, drip, t, seed)
            });
        }
    }

    pub fn pick(&self, world: &World, content: &Content, p: Vec2, t: f32) -> Option<Pick> {
        let mut best: Option<(f32, AgentRef)> = None;
        for v in &self.people {
            let pose = wv::person_pose(v, t);
            let f = pose.feet;
            let tall = if v.pose == sim::Pose::Sit { 62.0 } else { 84.0 };
            if (p.x - f.x).abs() < 20.0 && p.y < f.y + 8.0 && p.y > f.y - tall {
                // the one drawn on top (largest y) wins
                if best.is_none_or(|(y, _)| f.y > y) {
                    best = Some((f.y, v.agent));
                }
            }
        }
        if let Some((_, a)) = best {
            return Some(Pick::Agent(a));
        }
        let (tx, ty) = ((p.x / TILE).floor() as i32, (p.y / TILE).floor() as i32);
        let _ = content;
        if let Some(uid) = world.grid().object_at(tx, ty) {
            return Some(Pick::Furniture(uid));
        }
        world.grid().in_bounds(tx, ty).then_some(Pick::Tile(tx, ty))
    }

    /// Screen-independent world position of an agent's head (bubbles, follow camera).
    pub fn head_of(&self, a: AgentRef, t: f32) -> Option<Vec2> {
        let v = self.people.iter().find(|v| v.agent == a)?;
        let pose = wv::person_pose(v, t);
        let h = if v.pose == sim::Pose::Sit { 70.0 } else { 92.0 };
        Some(pose.feet - vec2(0.0, h))
    }
}

/// A dashed ellipse ring (14 dashes) — the colour-blind "mop here" cue round a blot.
fn dashed_ellipse(c: Vec2, rx: f32, ry: f32, col: Color) {
    let n = 14;
    for i in 0..n {
        let a0 = i as f32 / n as f32 * std::f32::consts::TAU;
        let a1 = a0 + std::f32::consts::TAU / n as f32 * 0.55;
        draw_line(
            c.x + a0.cos() * rx,
            c.y + a0.sin() * ry,
            c.x + a1.cos() * rx,
            c.y + a1.sin() * ry,
            1.3,
            col,
        );
    }
}

/// A soft muddy blot on the floor (rain from the street, spilled coffee).
fn draw_dirt_blot(c: Vec2, seed: i32) {
    let col = Color::new(0.24, 0.17, 0.13, 0.42);
    let j = |k: i32| ((seed * 37 + k * 101) % 97) as f32 / 97.0 - 0.5;
    draw_ellipse(c.x, c.y, 17.0, 7.5, 0.0, col);
    draw_ellipse(c.x + 9.0 + j(1) * 6.0, c.y + 2.0, 8.0, 4.0, 0.0, col);
    draw_ellipse(c.x - 10.0 + j(2) * 5.0, c.y - 2.5, 7.0, 3.2, 0.0, col);
    draw_ellipse(
        c.x - 2.0,
        c.y - 1.5,
        10.0,
        3.5,
        0.0,
        Color::new(0.3, 0.22, 0.17, 0.3),
    );
    // two footprints of whoever walked through
    for (dx, dy) in [(4.0, -6.0), (12.0, -2.0)] {
        draw_ellipse(c.x + dx + j(3) * 4.0, c.y + dy, 2.6, 1.6, 0.0, col);
    }
}

/// A patch of confetti and a curl of paper streamer on the floor (Silvestr, after midnight):
/// the dirt blot's place and size, so the mop takes it the same way.
fn draw_confetti_blot(c: Vec2, seed: i32) {
    const PAPER: [Color; 5] = [
        Color::new(1.0, 0.8, 0.36, 0.9),
        Color::new(0.5, 0.88, 0.62, 0.9),
        Color::new(1.0, 0.52, 0.7, 0.9),
        Color::new(0.55, 0.78, 1.0, 0.9),
        Color::new(0.86, 0.8, 1.0, 0.9),
    ];
    let h = |k: i32| crate::render::draw::hash01((seed * 131 + k * 17) as u32);
    // a faint scuff under it, so it sits on the boards
    draw_ellipse(c.x, c.y, 18.0, 7.0, 0.0, Color::new(0.2, 0.15, 0.2, 0.12));
    // the streamer: a ribbon curling across the patch
    let col = PAPER[(h(1) * 5.0) as usize % 5];
    let x0 = c.x - 16.0 + 4.0 * h(2);
    let mut prev = vec2(x0, c.y + 1.0);
    for i in 1..=10 {
        let k = i as f32 / 10.0;
        let p = vec2(
            x0 + 30.0 * k,
            c.y + 1.0 + (k * 9.0 + h(3) * 3.0).sin() * 3.6 - 2.0 * k,
        );
        draw_line(prev.x, prev.y, p.x, p.y, 2.2, col);
        prev = p;
    }
    // the confetti: little squares, each turned its own way
    for i in 0..9 {
        let p = c + vec2((h(10 + i) - 0.5) * 34.0, (h(30 + i) - 0.5) * 13.0);
        let a = h(50 + i) * std::f32::consts::PI;
        let (s, co) = a.sin_cos();
        let d = 2.2;
        let corner = |dx: f32, dy: f32| p + vec2(dx * co - dy * s, dx * s + dy * co);
        let q = [
            corner(-d, -d * 0.7),
            corner(d, -d * 0.7),
            corner(d, d * 0.7),
            corner(-d, d * 0.7),
        ];
        let col = PAPER[(h(70 + i) * 5.0) as usize % 5];
        draw_triangle(q[0], q[1], q[2], col);
        draw_triangle(q[0], q[2], q[3], col);
    }
}

/// Warm interior fill colour and its strength (alpha into the light map, × the power level).
const INTERIOR_FILL: Color = Color::new(1.0, 0.86, 0.74, 1.0);
const INTERIOR_FILL_STRENGTH: f32 = 0.34;

/// The fill follows the night: strongest in the deep indigo hours, gentle at dusk and dawn
/// (when the ambient is already light), so early evening never looks washed out.
fn interior_fill_strength(ambient: Color) -> f32 {
    let lum = 0.3 * ambient.r + 0.59 * ambient.g + 0.11 * ambient.b;
    let dark = ((0.6 - lum) / 0.32).clamp(0.3, 1.0);
    INTERIOR_FILL_STRENGTH * dark
}

/// Would a pendant lamp at `origin` hang its shade over one of the board faces `boards`
/// (world rects)? Its light stays; only the shade is not drawn over the chalk.
fn covers_board(origin: Vec2, boards: &[Rect]) -> bool {
    let shade = crate::render::pendant_shade_rect(origin);
    boards.iter().any(|b| b.overlaps(&shade))
}

/// Tile-aligned x positions (world px) for the bar's pendant lamps: one every ~2.5 tiles,
/// inset from the counter's ends.
fn bar_pendant_columns(x0: f32, x1: f32) -> Vec<f32> {
    let tiles = ((x1 - x0) / TILE).round() as i32;
    if tiles < 2 {
        return vec![x0];
    }
    let n = ((tiles as f32 / 2.5).round() as i32).clamp(1, 6);
    (0..n)
        .map(|i| {
            let f = (i as f32 + 0.5) / n as f32;
            x0 + (f * tiles as f32).floor() * TILE
        })
        .collect()
}

/// When the candles count as lit from, at `t`: now (they light up table by table) when the
/// scene watched them being lit; long ago (all burning at once) after a load or a jump into
/// the night, or in calm motion.
fn candles_lit_from(seen_out: bool, calm: bool, t: f32) -> f32 {
    if seen_out && !calm { t } else { t - 1000.0 }
}

#[cfg(test)]
mod candle_tests {
    use super::*;

    /// Every candle burning: well past the last table's turn.
    fn all_lit(since: f32, t: f32, tables: usize) -> bool {
        (0..tables).all(|i| t - since - i as f32 * 0.45 >= crate::render::CANDLE_LIGHT_SECS)
    }

    #[test]
    fn candles_light_one_by_one_only_when_seen_being_lit() {
        let t = 50.0;
        // the night starts in front of the player: table by table
        assert!(!all_lit(candles_lit_from(true, false, t), t, 8));
        // a load mid-night, or calm motion: all at once
        assert!(all_lit(candles_lit_from(false, false, t), t, 8));
        assert!(all_lit(candles_lit_from(true, true, t), t, 8));
    }
}

#[cfg(test)]
mod bar_light_tests {
    use super::*;

    #[test]
    fn a_pendant_over_the_board_face_is_left_out_others_stay() {
        let lamp = vec2(5.0 * TILE, 4.0 * TILE);
        let shade = crate::render::pendant_shade_rect(lamp);
        // a board face right where the shade hangs; one far away; none at all
        let face = Rect::new(shade.x - 20.0, shade.y + 4.0, 100.0, 60.0);
        assert!(covers_board(lamp, &[face]));
        let far = Rect::new(shade.x + 400.0, shade.y, 100.0, 60.0);
        assert!(!covers_board(lamp, &[far]));
        assert!(!covers_board(lamp, &[]));
    }

    #[test]
    fn bar_pendants_are_spread_over_the_counter_and_stay_on_it() {
        let cols = bar_pendant_columns(10.0 * TILE, 21.0 * TILE);
        assert!(cols.len() >= 3 && cols.len() <= 6, "{cols:?}");
        assert!(
            cols.windows(2).all(|w| w[1] - w[0] >= 2.0 * TILE),
            "{cols:?}"
        );
        assert!(cols.iter().all(|x| *x >= 10.0 * TILE && *x < 21.0 * TILE));
        assert_eq!(
            bar_pendant_columns(4.0 * TILE, 5.0 * TILE),
            vec![4.0 * TILE]
        );
    }

    #[test]
    fn the_interior_fill_is_stronger_in_the_deep_night_than_at_dusk() {
        let dusk = interior_fill_strength(ambient_for(0.0));
        let deep = interior_fill_strength(ambient_for(0.55));
        assert!(deep > dusk * 1.5, "dusk {dusk}, deep {deep}");
        assert!(deep <= INTERIOR_FILL_STRENGTH && dusk > 0.0);
    }
}

/// Where a seated person's order is: on the table in front (`at` = the cup's bottom point;
/// `table` = that tile, `seat` = the seat tile) or, on a seat that faces away from any table,
/// in the hand.
#[derive(Debug, Clone, Copy, PartialEq)]
enum SeatedOrder {
    Table {
        table: Vec2,
        seat: (i32, i32),
        at: Vec2,
    },
    InHand(Vec2),
}

/// The cool light of a guest's phone screen at night.
const PHONE_GLOW: Color = Color::new(0.62, 0.72, 1.0, 1.0);

/// Karolina herself (the player), in the café's crowd.
fn is_karolina(v: &AgentView) -> bool {
    matches!(v.agent, AgentRef::Staff(_)) && v.look.preset.as_deref() == Some("player")
}

/// A seated guest's pastime between sips (render-only, from the look's seed; the quiet guy
/// has his laptop).
/// Below this share of the current wait's patience a waiting guest looks impatient (well
/// before the "about to leave" alert, `sim::PATIENCE_NEARLY_OUT`).
const IMPATIENT_SHARE: f32 = 0.35;

/// A guest's face in the café, from how their visit goes (so the room shows its mood at a
/// glance): impatient while a wait runs out or after leaving upset, a frown when unhappy, a
/// smile when happy (the same satisfaction bands as the journal's photos). Staff and
/// Karolina keep their own neutral face.
fn live_expression(world: &World, v: &AgentView) -> Expression {
    match v.agent {
        AgentRef::Guest(id) => world
            .party_of_guest(id)
            .map_or(Expression::Neutral, guest_expression),
        AgentRef::Staff(_) => Expression::Neutral,
    }
}

pub(super) fn guest_expression(p: &sim::Party) -> Expression {
    let waiting = matches!(
        p.state,
        sim::PartyState::Queue | sim::PartyState::WaitOrder | sim::PartyState::WaitFood
    );
    let full = if p.wait_full > 0.0 {
        p.wait_full
    } else {
        p.patience_max
    };
    if p.angry || (waiting && full > 0.0 && p.patience < full * IMPATIENT_SHARE) {
        Expression::Impatient
    } else if p.satisfaction < 35.0 {
        Expression::Sad
    } else if p.satisfaction >= 72.0 && !left_unserved(p) {
        Expression::Smile
    } else {
        Expression::Neutral
    }
}

/// Walking out without having been served (a Cozy guest whose wait ran out leaves content,
/// `GuestForgiven`): calm at best, never a smile (0.4.2 playtest: a party that waited 36 min for
/// food got up beaming).
fn left_unserved(p: &sim::Party) -> bool {
    p.state == sim::PartyState::Leaving && p.served_at.is_none()
}

/// How late it is for the seated guests' pastimes, 0..1 (more of them doze off after 02:30).
fn late_share(minute: u32) -> f32 {
    ((minute as f32 - 270.0) / 150.0).clamp(0.0, 1.0)
}

impl super::GameScreen {
    /// QA (`SHIFTELLA_MOOD_LOG`): each guest's face as the café draws it — the guest, their
    /// head on screen (UI units), the face, whether they doze in their seat, and their
    /// party's state and satisfaction.
    #[allow(clippy::type_complexity)]
    pub fn guest_faces(
        &self,
        ui: &crate::ui::Ui,
    ) -> Vec<(u32, Vec2, Expression, bool, Option<(sim::PartyState, f32)>)> {
        let late = late_share(self.world.minute());
        self.scene
            .people
            .iter()
            .filter_map(|v| {
                let AgentRef::Guest(id) = v.agent else {
                    return None;
                };
                let head = self.scene.head_of(v.agent, self.scene.life_t)?;
                Some((
                    id,
                    super::hud::world_to_ui(self, ui, head),
                    live_expression(&self.world, v),
                    seat_pastime(v, late) == SeatPastime::Doze,
                    self.world
                        .party_of_guest(id)
                        .map(|p| (p.state, p.satisfaction)),
                ))
            })
            .collect()
    }
}

fn seat_pastime(v: &AgentView, late: f32) -> SeatPastime {
    let seated_guest = matches!(v.agent, AgentRef::Guest(_)) && v.pose == sim::Pose::Sit;
    if !seated_guest || v.look.preset.as_deref() == Some("anwar") {
        return SeatPastime::None;
    }
    SeatPastime::pick(v.look.seed, late)
}

fn seated_order(
    v: &AgentView,
    pose: &PersonPose,
    table_tiles: &std::collections::HashSet<(i32, i32)>,
) -> Option<SeatedOrder> {
    let (sx, sy) = v.seat_tile?;
    let f = pose.facing;
    let dir = match f {
        Facing::Left => vec2(-1.0, 0.0),
        Facing::Right => vec2(1.0, 0.0),
        Facing::Up => vec2(0.0, -1.0),
        Facing::Down => vec2(0.0, 1.0),
    };
    let at_table = table_tiles.contains(&(sx + dir.x as i32, sy + dir.y as i32));
    if !at_table && v.holding.is_some() {
        let side = if f == Facing::Left { -13.0 } else { 13.0 };
        return Some(SeatedOrder::InHand(pose.feet + vec2(side, -34.0)));
    }
    let table = vec2(sx as f32, sy as f32) + dir;
    let side = if f == Facing::Left { 0.7 } else { 0.3 };
    Some(SeatedOrder::Table {
        table,
        seat: (sx, sy),
        at: (table + vec2(side, 0.42)) * TILE - vec2(0.0, 30.0),
    })
}

#[cfg(test)]
mod beside_tests {
    use super::*;

    /// The café's ends on screen (px) for a camera (the test screen is 1280×720).
    fn ends(s: &WorldScene, cam: &WorldCamera) -> (f32, f32) {
        let sx = |x: f32| 640.0 + (x - cam.center.x) * cam.zoom;
        (sx(0.0), sx(s.size.0 as f32 * TILE))
    }

    #[test]
    fn the_day_overview_keeps_the_cafe_clear_of_the_planner_and_nothing_else_moves() {
        let s = WorldScene::new();
        let screen = Rect::new(0.0, 0.0, 1280.0, 720.0);
        let base = s.overview_camera(screen);
        let none = s.overview_camera_beside(screen, 0.0);
        assert_eq!((base.center, base.zoom), (none.center, none.zoom));
        // a planner card from 1280 − 342 px: left just enough, zoomed out only if needed
        for reserve in [200.0, 342.0, 420.0, 520.0] {
            let cam = s.overview_camera_beside(screen, reserve);
            let (l, r) = ends(&s, &cam);
            assert!(r <= 1280.0 - reserve + 0.5, "{reserve}: right end at {r}");
            assert!(l >= BESIDE_GAP - 0.5, "{reserve}: left end at {l}");
            assert!(cam.zoom <= base.zoom + 1e-4);
            // the clamp's x is the overview's: the frame holds still
            let x = s.beside_x(cam.center.x + 50.0, cam.zoom, 1280.0, reserve);
            assert!((x - cam.center.x).abs() < 0.01);
        }
        // a card that already clears the café: the overview as it was
        let (_, r) = ends(&s, &base);
        let clear = s.overview_camera_beside(screen, 1280.0 - r - 1.0);
        assert!((clear.center - base.center).length() < 0.01 && clear.zoom == base.zoom);
    }
}
