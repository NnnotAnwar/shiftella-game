//! The world camera: pan and zoom, like in colony sims.
//!
//! The world is measured in world pixels: one tile = `map::TILE` (64).
//! `zoom` = screen pixels per world pixel.
//!
//! Controls: the arrows (Settings → Controls, the camera row), WASD too while Karolina can't
//! walk (by day, build mode; Shift + WASD at night — `screens::game::steer_ui` sorts the keys
//! out and hands [`WorldCamera::update_keys`] a direction), right (middle) button drag to
//! move, mouse wheel to zoom towards the cursor. A key pan eases in and glides out a little.

use macroquad::prelude::*;

const MIN_ZOOM: f32 = 0.2;
const MAX_ZOOM: f32 = 3.0;
/// Keyboard pan speed, in screen pixels per second (the same on screen at every zoom: slower
/// over the world when zoomed in, faster zoomed out).
const PAN_SPEED: f32 = 900.0;
/// How quickly a key pan reaches its speed / settles after the key is let go (seconds, the
/// time constant of the ease).
const PAN_EASE: f32 = 0.07;

/// The window in pixels — a fixed 1280×720 in unit tests, which build screens headless (no
/// macroquad context there: the dev build's tests open every screen).
pub fn screen_px() -> Rect {
    #[cfg(test)]
    {
        Rect::new(0.0, 0.0, 1280.0, 720.0)
    }
    #[cfg(not(test))]
    {
        Rect::new(0.0, 0.0, screen_width(), screen_height())
    }
}

pub struct WorldCamera {
    /// The world point at the centre of the screen.
    pub center: Vec2,
    pub zoom: f32,
    drag_last: Option<Vec2>,
    /// The last update panned it (keys or a drag — not the wheel): the walking follow stops
    /// for that, not for a zoom.
    pub panned: bool,
    /// The key pan's velocity (screen px / s): eases towards the held direction.
    pan_vel: Vec2,
}

impl WorldCamera {
    /// A camera at `center` (world px) with `zoom` — no window needed (headless tests).
    pub fn at(center: Vec2, zoom: f32) -> Self {
        Self {
            center,
            zoom: zoom.clamp(MIN_ZOOM, MAX_ZOOM),
            drag_last: None,
            panned: false,
            pan_vel: Vec2::ZERO,
        }
    }

    /// A camera that shows the whole world of `world_size`
    /// inside the screen rectangle `area` (screen pixels).
    pub fn fit(world_size: Vec2, area: Rect) -> Self {
        let zoom = (area.w / world_size.x)
            .min(area.h / world_size.y)
            .clamp(MIN_ZOOM, MAX_ZOOM);
        let screen_center = screen_px().size() / 2.0;
        let center = world_size / 2.0 - (area.center() - screen_center) / zoom;
        Self {
            center,
            zoom,
            drag_last: None,
            panned: false,
            pan_vel: Vec2::ZERO,
        }
    }

    /// Screen point → world point.
    pub fn screen_to_world(&self, screen: Vec2) -> Vec2 {
        let screen_center = vec2(screen_width(), screen_height()) / 2.0;
        self.center + (screen - screen_center) / self.zoom
    }

    /// The macroquad camera the world is drawn with.
    pub fn to_camera2d(&self) -> Camera2D {
        Camera2D {
            target: self.center,
            // Positive Y: for the screen (no render target) macroquad flips the axis
            // itself, so world Y points down like the screen.
            zoom: vec2(
                2.0 * self.zoom / screen_width(),
                2.0 * self.zoom / screen_height(),
            ),
            ..Default::default()
        }
    }

    /// Camera input with the live keys (walking and the camera keys both pan; the café's own
    /// camera sorts the keys out itself and calls [`WorldCamera::update_keys`]). Works while
    /// paused too (real frame time). Returns whether the player moved it (keys, a drag, the
    /// wheel).
    pub fn update(&mut self) -> bool {
        use crate::settings::keys;
        let a = keys::held(&keys::PAN, is_key_down);
        let m = keys::held(&keys::MOVE, is_key_down);
        self.update_keys(vec2((a.0 + m.0) as f32, (a.1 + m.1) as f32))
    }

    /// [`WorldCamera::update`] with the key direction already read (`dir`: x right, y down;
    /// zero = no pan key held). Returns whether the player moved it — that ends a follow.
    pub fn update_keys(&mut self, dir: Vec2) -> bool {
        let mut moved = self.pan(dir, get_frame_time());
        self.panned = moved;

        // Drag with the right or middle button
        let mouse = Vec2::from(mouse_position());
        if is_mouse_button_down(MouseButton::Right) || is_mouse_button_down(MouseButton::Middle) {
            if let Some(last) = self.drag_last {
                self.center -= (mouse - last) / self.zoom;
                moved |= mouse.distance(last) > 0.5;
                self.panned |= mouse.distance(last) > 0.5;
            }
            self.drag_last = Some(mouse);
        } else {
            self.drag_last = None;
        }

        // Wheel zoom that keeps the point under the cursor in place
        let wheel = mouse_wheel().1;
        if wheel != 0.0 {
            let before = self.screen_to_world(mouse);
            let factor = (wheel * 0.1).clamp(-0.5, 0.5).exp();
            self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
            let after = self.screen_to_world(mouse);
            self.center += before - after;
            moved = true;
        }
        moved
    }

    /// A key pan step: the velocity eases towards `dir` at [`PAN_SPEED`] (so a tap nudges,
    /// a hold runs, a release glides to a stop in a few frames). Headless — no window needed.
    /// True while a direction is held.
    pub fn pan(&mut self, dir: Vec2, dt: f32) -> bool {
        let dt = dt.clamp(0.0, 0.1);
        let want = dir
            .clamp(Vec2::splat(-1.0), Vec2::splat(1.0))
            .normalize_or_zero()
            * PAN_SPEED;
        let k = 1.0 - (-dt / PAN_EASE).exp();
        self.pan_vel = self.pan_vel.lerp(want, k);
        if want == Vec2::ZERO && self.pan_vel.length() < 8.0 {
            self.pan_vel = Vec2::ZERO;
        }
        self.center += self.pan_vel * dt / self.zoom.max(0.01);
        want != Vec2::ZERO
    }

    /// Drops the key pan's glide (something else takes the camera: the follow, Home).
    pub fn stop_pan(&mut self) {
        self.pan_vel = Vec2::ZERO;
    }

    /// A key pan is still moving it (held or gliding out).
    pub fn panning(&self) -> bool {
        self.pan_vel != Vec2::ZERO
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_pan_eases_in_runs_and_glides_to_a_stop() {
        let mut c = WorldCamera::at(vec2(500.0, 300.0), 1.0);
        let dt = 1.0 / 60.0;
        assert!(c.pan(vec2(1.0, 0.0), dt));
        let first = c.center.x - 500.0;
        assert!(
            first > 0.0 && first < PAN_SPEED * dt * 0.5,
            "eases in: {first}"
        );
        for _ in 0..30 {
            c.pan(vec2(1.0, 0.0), dt);
        }
        let x = c.center.x;
        c.pan(vec2(1.0, 0.0), dt);
        let step = c.center.x - x;
        assert!((step - PAN_SPEED * dt).abs() < 1.0, "full speed: {step}");
        assert_eq!(c.center.y, 300.0);
        // let go: a short glide, then still
        assert!(!c.pan(Vec2::ZERO, dt));
        let mut frames = 0;
        while c.panning() && frames < 120 {
            c.pan(Vec2::ZERO, dt);
            frames += 1;
        }
        assert!(frames < 30, "settles in half a second: {frames}");
        let rest = c.center;
        c.pan(Vec2::ZERO, dt);
        assert_eq!(c.center, rest);
    }

    #[test]
    fn the_pan_keeps_its_screen_speed_at_any_zoom_and_diagonals_are_not_faster() {
        let run = |zoom: f32, dir: Vec2| {
            let mut c = WorldCamera::at(Vec2::ZERO, zoom);
            for _ in 0..60 {
                c.pan(dir, 1.0 / 60.0);
            }
            c.center * c.zoom
        };
        let near = run(2.0, vec2(1.0, 0.0));
        let far = run(0.5, vec2(1.0, 0.0));
        assert!((near.x - far.x).abs() < 1.0, "{near} {far}");
        let diag = run(1.0, vec2(1.0, 1.0)).length();
        let straight = run(1.0, vec2(0.0, 1.0)).length();
        assert!((diag - straight).abs() < 1.0, "{diag} {straight}");
    }

    #[test]
    fn stop_pan_drops_the_glide() {
        let mut c = WorldCamera::at(Vec2::ZERO, 1.0);
        for _ in 0..10 {
            c.pan(vec2(0.0, -1.0), 1.0 / 60.0);
        }
        c.stop_pan();
        assert!(!c.panning());
        let at = c.center;
        c.pan(Vec2::ZERO, 1.0 / 60.0);
        assert_eq!(c.center, at);
    }
}
