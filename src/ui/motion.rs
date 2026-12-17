//! Settings → Accessibility → **Calm motion**: one switch that quiets what moves on its own.
//!
//! With it on: camera moves cut instead of gliding (story scenes, the camera hints of the
//! night), markers and arrows stop bobbing, glows and rings hold a steady brightness instead
//! of pulsing, lamps and holo signs stop flickering, and the mini-games' sparkles and stage
//! flashes are left out. What carries meaning still shows — a marker still marks, a glow
//! still lights (at its middle brightness), a moving guest still walks.
//!
//! Set once per frame by [`crate::settings::Settings::apply_ui`]; read anywhere (render,
//! UI, mini-games, cutscenes) without passing it down.
//!
//! ```ignore
//! let bob = motion::wave(t * 2.0) * 1.2;          // 0 when calm
//! let a = 0.4 + 0.3 * motion::pulse(t * 3.2);     // 0.5 when calm (0..1 otherwise)
//! if motion::calm() { /* cut the camera */ }
//! ```

use std::cell::Cell;

thread_local! {
    static CALM: Cell<bool> = const { Cell::new(false) };
}

/// Turns calm motion on or off (the settings, every frame).
pub fn set_calm(on: bool) {
    CALM.with(|c| c.set(on));
}

/// Calm motion is on.
pub fn calm() -> bool {
    CALM.with(Cell::get)
}

/// `phase.sin()`, or 0 when calm (a bob or a sway around its rest position).
pub fn wave(phase: f32) -> f32 {
    if calm() { 0.0 } else { phase.sin() }
}

/// A 0..1 pulse (`0.5 + 0.5 sin`), or a steady 0.5 when calm (a glow at its middle
/// brightness).
pub fn pulse(phase: f32) -> f32 {
    if calm() { 0.5 } else { 0.5 + 0.5 * phase.sin() }
}

/// How much decorative motion to keep (sparkles, flashes, swells): 1, or 0 when calm.
pub fn amount() -> f32 {
    if calm() { 0.0 } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calm_holds_waves_and_pulses_still() {
        set_calm(false);
        assert!((wave(1.0) - 1.0f32.sin()).abs() < 1e-6);
        assert!((pulse(0.0) - 0.5).abs() < 1e-6);
        assert!((pulse(std::f32::consts::FRAC_PI_2) - 1.0).abs() < 1e-6);
        assert_eq!(amount(), 1.0);
        set_calm(true);
        for p in [0.0, 0.7, 1.6, 3.0, 4.4] {
            assert_eq!(wave(p), 0.0);
            assert_eq!(pulse(p), 0.5);
        }
        assert_eq!(amount(), 0.0);
        set_calm(false);
        assert!(!calm());
    }
}
