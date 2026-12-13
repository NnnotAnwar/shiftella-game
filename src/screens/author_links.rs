//! The quiet row of the author's links (`anwar-os.com · GitHub`) in the main menu's corner and
//! under «Made by» in the credits. Small text links: brighter and underlined on hover, a soft
//! pill when focused by the keyboard (the menu's ↑ ↓). Opening is [`crate::links::open`].

use macroquad::prelude::*;

use crate::links::Link;
use crate::ui::draw::{Paint, fill_rrect, hline, mix, with_a};
use crate::ui::{TextStyle, Ui, Weight};

/// Space between a link and the `·` on each side of it.
const SEP_GAP: f32 = 7.0;
/// The hit area around a label (wider and taller than the text: easy to click).
const PAD_X: f32 = 5.0;
const HIT_H: f32 = 22.0;

/// What the row did this frame.
#[derive(Debug, Default, Clone, Copy)]
pub struct LinksOut {
    /// Clicked with the mouse.
    pub clicked: Option<Link>,
    /// Index in [`Link::ALL`] under the mouse.
    pub hovered: Option<usize>,
}

fn style(ui: &Ui) -> TextStyle {
    ui.theme.small().weight(Weight::Medium)
}

/// Width of the whole row.
pub fn row_width(ui: &Ui) -> f32 {
    let st = style(ui);
    let sep = ui.fonts.measure("·", &st);
    Link::ALL
        .iter()
        .map(|l| ui.fonts.measure(l.label(), &st))
        .sum::<f32>()
        + (Link::ALL.len() - 1) as f32 * (sep + 2.0 * SEP_GAP)
}

/// Draws the row from `x` on the text baseline `base` (as [`crate::ui::Fonts::draw`]).
/// `focus` = the link the keyboard is on (index in [`Link::ALL`]); `tip` = the hover tooltip
/// («opens in your browser»).
pub fn draw_row(
    ui: &mut Ui,
    key: &str,
    x: f32,
    base: f32,
    focus: Option<usize>,
    tip: &str,
) -> LinksOut {
    let th = ui.theme.clone();
    let st = style(ui);
    let sep_st = st.color(th.text_disabled);
    let sep_w = ui.fonts.measure("·", &st);
    // the middle of the lower-case letters: the hit area and the focus pill centre on it
    let cy = base - st.pt() * 0.36;
    let mut out = LinksOut::default();
    let mut lx = x;
    for (i, link) in Link::ALL.iter().enumerate() {
        if i > 0 {
            ui.fonts.draw("·", lx + SEP_GAP, base, &sep_st);
            lx += sep_w + 2.0 * SEP_GAP;
        }
        let w = ui.fonts.measure(link.label(), &st);
        let hit = Rect::new(lx - PAD_X, cy - HIT_H / 2.0, w + 2.0 * PAD_X, HIT_H);
        let id = ui.id((key, "author_link", i));
        let resp = ui.interact(id, hit);
        // its own layer: a click here is not a click on the screen behind (the credits skip)
        ui.region(hit);
        if resp.hovered {
            out.hovered = Some(i);
        }
        if resp.clicked {
            out.clicked = Some(*link);
        }
        ui.tooltip(&resp, tip);
        let focused = focus == Some(i);
        let fk = ui.ease_value(id.with("focus"), if focused { 1.0 } else { 0.0 }, 0.06);
        if fk > 0.01 {
            crate::ui::draw::push_alpha(fk);
            fill_rrect(
                hit,
                7.0,
                Paint::horizontal(hit, with_a(th.indigo, 0.26), with_a(th.violet, 0.10)),
            );
            crate::ui::draw::pop_alpha();
        }
        let lit = resp.hover_t.max(fk);
        let ink = mix(th.text_dim, th.indigo_300, lit);
        ui.fonts.draw(link.label(), lx, base, &st.color(ink));
        if lit > 0.01 {
            hline(lx, lx + w, base + 2.5, with_a(th.indigo_300, 0.7 * lit));
        }
        lx += w;
    }
    out
}
