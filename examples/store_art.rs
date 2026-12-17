//! Store art: the main menu's backdrop (Café Nocturne from the rainy street) rendered
//! off-screen at any size, without the menu, for the Steam capsules and library art
//! (`store/steam/README.md`).
//!
//! * `SHIFTELLA_SHOT=path.png` — where to save (required)
//! * `SHIFTELLA_ART=WxH` — the image size in px (default 6400x3600: the stage at 4×, cropped
//!   and downscaled by `store/steam/make_art.py`)
//! * `SHIFTELLA_T=<s>` — the scene's clock (default 9.5: a night train mid-way)
//! * `SHIFTELLA_LANG=cs|en|uk|ru` — the window and door signs (default en)
//!
//! Runs hidden (no window shown, no focus taken).

use macroquad::prelude::*;

use shiftella_game::i18n::Lang;
use shiftella_game::screens::menu::Backdrop;

fn window_conf() -> Conf {
    shiftella_game::platform::hide_for_automation();
    Conf {
        window_title: "Shiftella — store art".to_owned(),
        window_width: 640,
        window_height: 400,
        high_dpi: false,
        ..Default::default()
    }
}

fn size() -> (u32, u32) {
    std::env::var("SHIFTELLA_ART")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
        })
        .unwrap_or((6400, 3600))
}

#[macroquad::main(window_conf)]
async fn main() {
    let Ok(path) = std::env::var("SHIFTELLA_SHOT") else {
        eprintln!("set SHIFTELLA_SHOT=path.png");
        return;
    };
    let (w, h) = size();
    let t = std::env::var("SHIFTELLA_T")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(9.5);
    let lang = match std::env::var("SHIFTELLA_LANG").as_deref() {
        Ok("cs") => Lang::Cs,
        Ok("uk") => Lang::Uk,
        Ok("ru") => Lang::Ru,
        _ => Lang::En,
    };
    let font = load_ttf_font("assets/fonts/Inter-Bold.ttf").await.ok();
    let mut backdrop = Backdrop::new(font);
    backdrop.set_lang(lang);
    backdrop.t = t;

    let rt = render_target(w, h);
    rt.texture.set_filter(FilterMode::Linear);
    // a few frames, so textures and glyphs settle
    for _ in 0..3 {
        let (mut cam, k) = backdrop.camera_for(vec2(w as f32, h as f32));
        cam.render_target = Some(rt.clone());
        backdrop.draw_with(&cam, k);
        set_default_camera();
        clear_background(BLACK);
        next_frame().await;
    }
    // the render target holds the scene bottom-up (no y flip off-screen): flip the rows
    let mut img = rt.texture.get_texture_data();
    let row = w as usize * 4;
    let flipped: Vec<u8> = img
        .bytes
        .chunks_exact(row)
        .rev()
        .flatten()
        .copied()
        .collect();
    img.bytes = flipped;
    img.export_png(&path);
    println!("saved {path} ({w}x{h})");
}
