//! The endings' epilogues seen from outside (`Stage::Exterior`, `render::exterior`): the story
//! state picks the café's front — signed on the last morning: the installers and Šindelář
//! with the lamp; signed earlier: NONSTOP 24; closed: dark; saved: Café Nocturne at work —
//! and who is inside (a full café for the «full» light ending, a quiet one otherwise).

use macroquad::prelude::*;

use super::GameScreen;
use super::world_view::{self as wv, sim};
use crate::content::{Condition, Content, Weather};
use crate::cutscene::staging::ExteriorKind;
use crate::render::exterior::{
    ExteriorFrame, Facade, Shot, draw_exterior, draw_train_window_frame, view_rect,
};
use crate::ui::Ui;

/// The café's front for the shot, from the story.
pub fn facade(w: &sim::World, kind: ExteriorKind) -> Facade {
    match kind {
        ExteriorKind::Platform => Facade::Nocturne,
        ExteriorKind::TrainWindow => {
            if !w.signed_franchise() {
                Facade::Closed
            } else if w.sold_to_franchise() {
                Facade::Nonstop
            } else {
                // signed on the last morning: the installers come after her train
                Facade::Changing
            }
        }
    }
}

/// The frame of the shot on screen now, if a scene cut to one.
pub fn frame(g: &GameScreen, content: &Content) -> Option<ExteriorFrame> {
    let e = g.player.exterior()?;
    let w = &g.world;
    let full = w.eval_conditions(
        content,
        &[
            Condition::ArcsGoodAtLeast(3),
            Condition::ReputationAtLeast(50.0),
        ],
    );
    let rain = wv::rain_of(w.weather()).intensity;
    let snow = if w.weather() == Weather::Snow {
        1.0
    } else {
        0.0
    };
    Some(match e.kind {
        ExteriorKind::Platform => ExteriorFrame {
            shot: Shot::Platform,
            facade: facade(w, e.kind),
            t: e.t,
            look_at: e.look_at,
            light: 0.0,
            guests: if full { 5 } else { 1 },
            train: e.train,
            rain,
            snow,
            fog: 0.0,
        },
        ExteriorKind::TrainWindow => ExteriorFrame {
            shot: Shot::TrainWindow,
            facade: facade(w, e.kind),
            t: e.t,
            look_at: e.look_at,
            light: 0.32,
            guests: 0,
            train: None,
            rain: rain.min(1.0),
            snow,
            // down the line, the fog closes in
            fog: ((-e.look_at - 350.0) / 650.0).clamp(0.0, 0.9),
        },
    })
}

/// Draws the shot over the whole screen (the dialogue goes over it). False = no shot now.
pub fn draw(g: &GameScreen, content: &Content, ui: &Ui) -> bool {
    let Some(f) = frame(g, content) else {
        return false;
    };
    let s = ui.screen();
    clear_background(Color::from_hex(0x0d0c17));
    let view = view_rect(&f, s.w / s.h.max(1.0));
    let mut cam = Camera2D::from_display_rect(view);
    // from_display_rect is meant for render targets; for the screen flip Y
    cam.zoom.y = -cam.zoom.y;
    set_camera(&cam);
    draw_exterior(view, &f);
    if f.shot == Shot::TrainWindow {
        let ui_cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, s.w, s.h));
        let mut ui_cam = ui_cam;
        ui_cam.zoom.y = -ui_cam.zoom.y;
        set_camera(&ui_cam);
        draw_train_window_frame(Rect::new(0.0, 0.0, s.w, s.h), f.t);
    }
    true
}
