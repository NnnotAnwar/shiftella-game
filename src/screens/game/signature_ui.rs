//! The café's own drink (design/v0.2.md I.5): the compose card opened from the recipe book
//! (a base, 2–3 jars, a style, a name with one-click ideas), the chalkboard by the counter,
//! the toasts, and the i18n layer that puts the player's name everywhere a recipe name shows.

use std::rc::Rc;

use macroquad::prelude::*;

use super::world_view::sim;
use super::{Ctx, GameScreen};
use crate::content::Content;
use crate::content::handson::{MiniGameKind, SIGNATURE_RECIPE};
use crate::i18n::{I18n, Lang, format_money};
use crate::map::TILE;
use crate::settings::Locale;
use crate::ui::draw::{fill_rrect, line, stroke_rrect, with_a};
use crate::ui::handson::{TasteMark, taste_row};
use crate::ui::{
    Align, Button, Glass, Icon, IconButton, RectExt, TextStyle, ToastKind, Ui, Weight,
};
use sim::{SimEvent, World, signature};

/// The compose card's width.
const W: f32 = 476.0;
/// Chip height.
const CHIP_H: f32 = 24.0;
/// Width of the row labels on the left.
const LABEL_W: f32 = 88.0;
/// Name ideas shown at once.
const IDEAS: u32 = 3;

/// The compose card's state (what's picked so far).
#[derive(Debug, Clone, Default)]
pub struct SigUi {
    pub open: bool,
    pub base: Option<String>,
    pub jars: Vec<String>,
    pub style: Option<MiniGameKind>,
    pub name: String,
    /// Which page of name ideas.
    pub ideas: u32,
    /// Reopen the recipe book when the card closes.
    pub back_to_book: bool,
    /// Real time the board was last chalked (a soft glow).
    pub chalked_at: Option<f32>,
    /// The board's tile by the door for a grid version (`board_feet`).
    pub board_at: Option<(u32, Option<(i32, i32)>)>,
    /// The board's face in a texture and this frame's place for it.
    pub board: BoardCache,
}

impl GameScreen {
    /// Opens the compose card (prefilled with the café's drink when there is one).
    pub fn open_signature(&mut self, content: &Content) {
        let from_book = self.hands.book.is_some();
        self.hands.book = None;
        let mut st = SigUi {
            open: true,
            back_to_book: from_book,
            chalked_at: self.sig.chalked_at,
            ..Default::default()
        };
        match self.world.signature() {
            Some(d) => {
                st.base = Some(d.base.clone());
                st.jars = d.jars.clone();
                st.style = Some(d.style);
                st.name = d.name.clone();
            }
            None => {
                let first = self
                    .world
                    .signature_bases(content)
                    .into_iter()
                    .find(|(_, ready)| *ready)
                    .map(|(b, _)| b);
                st.base = first.map(|b| b.id.clone());
                st.style = first.and_then(|b| b.styles.first().copied());
            }
        }
        self.sig = st;
    }

    /// Closes the card (back to the book if it came from there).
    pub fn close_signature(&mut self) {
        let back = self.sig.back_to_book;
        self.sig.open = false;
        if back {
            self.open_book(None);
        }
    }

    /// Toasts for the drink (needs a locale; the board glows after a change).
    pub(super) fn signature_event(&mut self, e: &SimEvent, loc: Option<&Locale>) {
        let Some(loc) = loc else {
            return;
        };
        match e {
            SimEvent::SignatureComposed { name, first } => {
                self.sig.chalked_at = Some(self.time);
                let key = if *first {
                    "signature.composed"
                } else {
                    "signature.reworked"
                };
                let name = shown_name(loc.i18n, loc.lang, name);
                let title = loc.trf(key, &[("drink", &name)]);
                let body = first.then(|| loc.tr_owned("signature.composed_body"));
                self.push_ticker(Icon::Sparkle, title.clone());
                self.toast(ToastKind::Success, Icon::Sparkle, title, body);
            }
            SimEvent::SignatureInvite => {
                self.toast(
                    ToastKind::Event,
                    Icon::Note,
                    loc.tr_owned("signature.prompt"),
                    Some(loc.tr_owned("signature.prompt_body")),
                );
            }
            _ => {}
        }
    }
}

// ───────────────────────── i18n: the player's name everywhere ─────────────────────────

/// The drink's name as `lang` shows it. A picked name idea (`signature.suggest.<n>` in any
/// language — chosen in UA, played on in RU; or the player-bot's Czech pick on a dev jump)
/// follows the current language; a name the player typed stays exactly as typed.
pub fn shown_name(i18n: &I18n, lang: Lang, name: &str) -> String {
    let name = name.trim();
    let keys = (1..=signature::data().suggestions)
        .map(|n| format!("signature.suggest.{n}"))
        .chain(std::iter::once(SANDBOX_IDEA.to_string()));
    for key in keys {
        if Lang::ALL.iter().any(|l| i18n.get(*l, &key) == Some(name)) {
            return i18n.tr(lang, &key).to_string();
        }
    }
    name.to_string()
}

/// The name idea a Sandbox town gets in place of idea 1 («Holešovice Night»: a Sandbox café
/// isn't at Holešovice).
pub(crate) const SANDBOX_IDEA: &str = "signature.suggest.sandbox";

/// The key of name idea `n` (1-based): the story's list, with idea 1 swapped for
/// [`SANDBOX_IDEA`] in a Sandbox (and Challenge) run.
pub(crate) fn idea_key(n: u32, sandbox: bool) -> String {
    if sandbox && n == 1 {
        SANDBOX_IDEA.to_string()
    } else {
        format!("signature.suggest.{n}")
    }
}

fn stamp_of(d: &sim::SignatureDrink) -> u64 {
    let s = format!(
        "{}|{}|{}|{:?}|{}",
        d.name,
        d.base,
        d.jars.join("+"),
        d.style,
        d.made_night
    );
    sim::rng::hash_str(&s) | 1
}

/// Puts the drink's name (and its description, and the by-name wish lines with the name
/// filled in) into the i18n layer, so every place that shows `recipe.r_signature.name` or a
/// `house_special` wish shows the player's words. Cheap when nothing changed.
pub fn sync_i18n(i18n: &mut I18n, world: &World, content: &Content) {
    let stamp = world.signature().map_or(0, stamp_of);
    if i18n.override_stamp() == stamp {
        return;
    }
    i18n.clear_overrides();
    let Some(d) = world.signature() else {
        return;
    };
    let base = signature::data().base(&d.base);
    let wishes: Vec<&crate::content::handson::WishDef> = content
        .handson
        .wishes
        .wishes
        .iter()
        .filter(|w| w.favourite.iter().any(|f| f == SIGNATURE_RECIPE))
        .collect();
    for lang in Lang::ALL {
        let name = shown_name(i18n, lang, &d.name);
        let base_name = base
            .map(|b| i18n.tr(lang, &b.name_key()).to_string())
            .unwrap_or_default();
        let jars: Vec<String> = d
            .jars
            .iter()
            .map(|j| {
                let k = format!("ingredient.{j}.name");
                i18n.tr(lang, &k).to_lowercase()
            })
            .collect();
        let desc = i18n.trf(
            lang,
            "signature.desc",
            &[("base", &base_name), ("jars", &jars.join(", "))],
        );
        let lore = i18n.trf(
            lang,
            "signature.lore",
            &[("night", &d.made_night.to_string())],
        );
        let lines: Vec<(String, String)> = wishes
            .iter()
            .map(|w| {
                let k = signature::wish_line_key(&w.id);
                (w.key(), i18n.trf(lang, &k, &[("drink", &name)]))
            })
            .collect();
        i18n.set_override(lang, "recipe.r_signature.name", Some(name));
        i18n.set_override(lang, "recipe.r_signature.desc", Some(desc));
        i18n.set_override(lang, "recipe.r_signature.lore", Some(lore));
        for (k, v) in lines {
            i18n.set_override(lang, &k, Some(v));
        }
    }
    i18n.set_override_stamp(stamp);
}

// ───────────────────────── overlays: the book's button and the card ─────────────────────────

/// The book's "Our drink" button (under the open book) and the compose card.
pub fn overlays(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    if g.sig.open {
        card(g, ui, cx);
        return;
    }
    let pick_mode = g.hands.book.as_ref().is_some_and(|b| b.pick_for.is_some());
    if g.hands.book.is_none() || pick_mode || !g.world.signature_unlocked() {
        return;
    }
    let loc = cx.loc;
    let s = ui.screen();
    let book = book_rect(s);
    let label = match g.world.signature() {
        Some(d) => format!(
            "{} · «{}»",
            loc.tr("signature.book_button"),
            shown_name(loc.i18n, loc.lang, &d.name)
        ),
        None => loc.tr_owned("signature.book_button"),
    };
    let tip = loc.tr_owned("signature.book_button_hint");
    let b = Button::new(&label)
        .primary()
        .icon(Icon::Sparkle)
        .tooltip(&tip);
    let r = if book_button_in_page(s) {
        // no room under the book (a short window, a large UI scale): at the foot of the left
        // page, inside it — centred on the spine it ran over the napkins' page
        let mid = book.center().x;
        let page = Rect::new(book.x + 16.0, book.y, mid - book.x - 30.0, book.h);
        let bw = ui.button_width(&b).min(page.w);
        Rect::new(
            page.center().x - bw / 2.0,
            book.bottom() - 14.0 - 26.0,
            bw,
            26.0,
        )
    } else {
        let bw = ui.button_width(&b).min(book.w - 40.0);
        Rect::new(book.center().x - bw / 2.0, book.bottom() + 6.0, bw, 26.0)
    };
    ui.region(r);
    if ui.button("sig_book_btn", r, &b).clicked {
        g.open_signature(cx.content);
        g.sig.name = shown_name(loc.i18n, loc.lang, &g.sig.name);
    }
    // a little amber dot until there is one
    if g.world.signature().is_none() {
        let p = vec2(r.right() - 4.0, r.y + 4.0);
        let pulse = 0.6 + 0.4 * (g.time * 3.0).sin();
        crate::ui::draw::fill_circle(p, 4.0, with_a(ui.theme.amber, pulse));
    }
}

/// The open recipe book on screen `s` (as `ui::handson::recipe_book` places it).
fn book_rect(s: Rect) -> Rect {
    let bs = crate::ui::handson::BOOK_SIZE;
    Rect::new(
        (s.w - bs.x.min(s.w - 20.0)) / 2.0,
        (s.h - bs.y.min(s.h - 20.0)) / 2.0,
        bs.x.min(s.w - 20.0),
        bs.y.min(s.h - 20.0),
    )
}

/// The points the house drink's button takes at the foot of the book's left page.
pub(super) const BOOK_BUTTON_FOOTER: f32 = 34.0;

/// True when the house drink's button has no room under the book (it must keep clear of
/// the bottom bar, 44 pt): it goes inside the left page instead.
pub(super) fn book_button_in_page(s: Rect) -> bool {
    book_rect(s).bottom() + 6.0 + 26.0 > s.h - 44.0
}

fn row_label(ui: &mut Ui, r: Rect, text: &str) {
    let st = ui.theme.micro();
    ui.fonts.draw_in(&text.to_uppercase(), r, &st, Align::Left);
}

/// Chips flowing from `x` to `right`; returns the bottom.
#[allow(clippy::too_many_arguments)]
fn chip_flow(
    ui: &mut Ui,
    key: &str,
    x0: f32,
    right: f32,
    y0: f32,
    items: &[(String, bool, bool, Option<&str>)],
    mut on_click: impl FnMut(usize),
) -> f32 {
    let (mut x, mut y) = (x0, y0);
    for (i, (label, selected, enabled, tip)) in items.iter().enumerate() {
        let mut b = Button::new(label)
            .secondary()
            .selected(*selected)
            .disabled(!*enabled);
        if let Some(t) = tip {
            b = b.tooltip(t);
        }
        let w = (ui.button_width(&b) - 4.0).min(right - x0);
        if x + w > right && x > x0 {
            x = x0;
            y += CHIP_H + 5.0;
        }
        if ui.button((key, i), Rect::new(x, y, w, CHIP_H), &b).clicked {
            on_click(i);
        }
        x += w + 5.0;
    }
    y + CHIP_H
}

fn card(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    let content = cx.content;
    let loc = cx.loc;
    let t = ui.theme.clone();
    let s = ui.screen();
    let w = (s.w - 24.0).min(W);
    let d = signature::data();
    let bases = g.world.signature_bases(content);
    let jars_all = g.world.signature_jars();
    let base = g.sig.base.clone().and_then(|b| d.base(&b).cloned());
    // the height follows the jar rows (measured like the flow below)
    let jar_rows = {
        let mut rows = 1;
        let mut x = 0.0;
        let avail = w - 24.0 - LABEL_W;
        for j in &jars_all {
            let name = loc.tr_owned(&format!("ingredient.{j}.name"));
            let bw = ui.button_width(&Button::new(&name)) - 4.0;
            if x + bw > avail && x > 0.0 {
                rows += 1;
                x = 0.0;
            }
            x += bw + 5.0;
        }
        rows
    };
    // the bases wrap too (ru / uk at a large text size)
    let base_rows = {
        let mut rows = 1;
        let mut x = 0.0;
        let avail = w - 24.0 - LABEL_W;
        for (b, _) in &bases {
            let bw = ui.button_width(&Button::new(&loc.tr_owned(&b.name_key()))) - 4.0;
            if x + bw > avail && x > 0.0 {
                rows += 1;
                x = 0.0;
            }
            x += bw + 5.0;
        }
        rows
    };
    // header, the line from grandma, base, jars, style, tastes, name, ideas, footer
    let h = 44.0
        + 8.0
        + 20.0
        + (CHIP_H + 6.0)
        + (base_rows - 1) as f32 * (CHIP_H + 5.0)
        + jar_rows as f32 * (CHIP_H + 5.0)
        - 5.0
        + 6.0
        + (CHIP_H + 8.0)
        + (26.0 + 8.0)
        + 36.0
        + (CHIP_H + 10.0)
        + 40.0;
    let pr = Rect::new((s.w - w) / 2.0, ((s.h - h) / 2.0).max(84.0), w, h);
    g.anchors.push(("signature", pr));
    ui.region(pr);
    // solid: by day it lies over the planner, whose lines showed through the glass
    ui.glass(pr, &Glass::panel().solid());
    let (body, close) = ui.panel_header(pr, loc.tr("signature.title"), None, None);
    if close {
        g.close_signature();
        return;
    }
    let c = body.inset_xy(12.0, 8.0);
    let mut y = c.y;
    ui.fonts.draw_in(
        loc.tr("signature.sub"),
        Rect::new(c.x, y - 2.0, c.w, 18.0),
        &t.small().color(t.text_dim),
        Align::Left,
    );
    y += 20.0;
    let x0 = c.x + LABEL_W;
    // --- the base ----------------------------------------------------------------------------
    row_label(
        ui,
        Rect::new(c.x, y, LABEL_W, CHIP_H),
        loc.tr("signature.step.base"),
    );
    let not_ready = loc.tr_owned("signature.not_ready");
    let items: Vec<(String, bool, bool, Option<&str>)> = bases
        .iter()
        .map(|(b, ready)| {
            (
                loc.tr_owned(&b.name_key()),
                g.sig.base.as_deref() == Some(b.id.as_str()),
                *ready,
                (!*ready).then_some(not_ready.as_str()),
            )
        })
        .collect();
    let mut pick_base = None;
    y = chip_flow(ui, "sig_base", x0, c.right(), y, &items, |i| {
        pick_base = Some(i)
    });
    if let Some(i) = pick_base {
        let b = bases[i].0;
        g.sig.base = Some(b.id.clone());
        // its own jar can't be an extra; keep a style that suits it
        g.sig.jars.retain(|j| *j != b.ingredient);
        if !g.sig.style.is_some_and(|s| b.styles.contains(&s)) {
            g.sig.style = b.styles.first().copied();
        }
    }
    y += 6.0;
    // --- the jars ----------------------------------------------------------------------------
    row_label(
        ui,
        Rect::new(c.x, y, LABEL_W, CHIP_H),
        loc.tr("signature.step.jars"),
    );
    let full = g.sig.jars.len() >= d.jars.1;
    let items: Vec<(String, bool, bool, Option<&str>)> = jars_all
        .iter()
        .map(|j| {
            let on = g.sig.jars.iter().any(|x| x == j);
            let own = base.as_ref().is_some_and(|b| b.ingredient == *j);
            (
                loc.tr_owned(&format!("ingredient.{j}.name")),
                on,
                !own && (on || !full),
                None,
            )
        })
        .collect();
    let mut toggle = None;
    y = chip_flow(ui, "sig_jar", x0, c.right(), y, &items, |i| {
        toggle = Some(i)
    });
    if let Some(i) = toggle {
        let j = jars_all[i].to_string();
        if let Some(p) = g.sig.jars.iter().position(|x| *x == j) {
            g.sig.jars.remove(p);
        } else if g.sig.jars.len() < d.jars.1 {
            g.sig.jars.push(j);
        }
    }
    y += 6.0;
    // --- the style ---------------------------------------------------------------------------
    row_label(
        ui,
        Rect::new(c.x, y, LABEL_W, CHIP_H),
        loc.tr("signature.step.style"),
    );
    let styles: Vec<MiniGameKind> = base.as_ref().map(|b| b.styles.clone()).unwrap_or_default();
    let items: Vec<(String, bool, bool, Option<&str>)> = styles
        .iter()
        .map(|k| {
            (
                loc.tr_owned(&format!("signature.style.{}", k.id())),
                g.sig.style == Some(*k),
                true,
                None,
            )
        })
        .collect();
    let mut pick_style = None;
    y = chip_flow(ui, "sig_style", x0, c.right(), y, &items, |i| {
        pick_style = Some(i)
    });
    if let Some(i) = pick_style {
        g.sig.style = Some(styles[i]);
    }
    y += 8.0;
    // --- what it would be --------------------------------------------------------------------
    let preview = match (&g.sig.base, g.sig.style) {
        (Some(b), Some(st)) => Some(g.world.signature_preview(content, b, &g.sig.jars, st)),
        _ => None,
    };
    let row = Rect::new(c.x, y, c.w, 26.0);
    fill_rrect(row, 6.0, Color::new(0.03, 0.02, 0.09, 0.35));
    row_label(
        ui,
        Rect::new(row.x + 8.0, row.y, LABEL_W, row.h),
        loc.tr("signature.tastes"),
    );
    let mut problem: Option<String> = None;
    match &preview {
        Some(Ok(def)) => {
            let tags: Vec<_> = def
                .tags
                .iter()
                .map(|t| (super::hands_ui::taste_tag(*t), TasteMark::Want))
                .collect();
            let names = super::hands_ui::taste_names(&loc);
            taste_row(
                ui,
                "sig_tags",
                x0,
                row.center_y(),
                18.0,
                &tags,
                Some(&names),
            );
            let price = g.world.price_of(content, &def.base_item) + def.price_add;
            let txt = loc.trf(
                "signature.price",
                &[("price", &format_money(loc.lang, price as i64))],
            );
            ui.fonts.draw_in(
                &txt,
                row.inset_xy(8.0, 0.0),
                &t.small_medium().color(t.amber),
                Align::Right,
            );
        }
        Some(Err(e)) => {
            problem = Some(problem_text(&loc, e, &g.sig.jars));
        }
        None => problem = Some(loc.tr_owned("signature.need_base")),
    }
    if let Some(p) = &problem {
        ui.fonts.draw_in(
            p,
            Rect::new(x0, row.y, row.right() - x0 - 8.0, row.h),
            &t.small().color(t.text_dim),
            Align::Left,
        );
    }
    y = row.bottom() + 8.0;
    // --- the name ----------------------------------------------------------------------------
    row_label(
        ui,
        Rect::new(c.x, y, LABEL_W, 30.0),
        loc.tr("signature.step.name"),
    );
    let ir = Rect::new(x0, y, c.right() - x0 - 44.0, 30.0);
    let resp = ui.text_input(
        "sig_name",
        ir,
        &mut g.sig.name,
        loc.tr("signature.name_hint"),
        d.name_max,
    );
    let n = g.sig.name.chars().count();
    ui.fonts.draw_in(
        &format!("{n}/{}", d.name_max),
        Rect::new(ir.right() + 4.0, y, 40.0, 30.0),
        &t.small()
            .color(if n >= d.name_max { t.amber } else { t.text_dim }),
        Align::Right,
    );
    y += 36.0;
    // --- name ideas: one click takes one -------------------------------------------------------
    row_label(
        ui,
        Rect::new(c.x, y, LABEL_W, CHIP_H),
        loc.tr("signature.ideas"),
    );
    let pages = (d.suggestions / IDEAS).max(1);
    let page = g.sig.ideas % pages;
    let seed = g.world.night() + base.as_ref().map_or(0, |b| b.id.len() as u32);
    let sandbox = g.world.mode() == sim::Mode::Sandbox;
    let ideas: Vec<String> = (0..IDEAS.min(d.suggestions))
        .map(|i| {
            let n = 1 + (page * IDEAS + i + seed * IDEAS) % d.suggestions.max(1);
            loc.tr_owned(&idea_key(n, sandbox))
        })
        .collect();
    let mut x = x0;
    let more = Rect::new(c.right() - CHIP_H, y, CHIP_H, CHIP_H);
    for (i, idea) in ideas.iter().enumerate() {
        let b = Button::new(idea)
            .ghost()
            .selected(g.sig.name.trim() == idea.as_str());
        let bw = ui.button_width(&b) - 4.0;
        if x + bw > more.x - 6.0 {
            continue;
        }
        if ui
            .button(("sig_idea", i), Rect::new(x, y, bw, CHIP_H), &b)
            .clicked
        {
            g.sig.name = idea.clone();
        }
        x += bw + 5.0;
    }
    let more_tip = loc.tr_owned("signature.more_ideas");
    if ui
        .icon_button(
            "sig_more",
            more,
            Icon::Repeat,
            &IconButton::ghost().size(13.0).tooltip(&more_tip),
        )
        .clicked
    {
        g.sig.ideas = g.sig.ideas.wrapping_add(1);
    }
    y += CHIP_H + 10.0;
    // --- the footer: when it can change, and the button ---------------------------------------
    crate::ui::draw::hline(c.x, c.right(), y - 4.0, t.divider);
    let next = g.world.signature_next_change();
    let has = g.world.signature().is_some();
    let status = match next {
        Some(n) => loc.trf("signature.locked", &[("night", &n.to_string())]),
        None if has
            && g.world
                .signature()
                .is_some_and(|d| d.changed_night == g.world.night()) =>
        {
            loc.tr_owned("signature.tweak")
        }
        None if has => loc.tr_owned("signature.once_a_week"),
        None => String::new(),
    };
    let asked = g.world.signature_asked_served();
    let status = if asked > 0 {
        let a = loc.trf("signature.asked", &[("n", &asked.to_string())]);
        if status.is_empty() {
            a
        } else {
            format!("{status} · {a}")
        }
    } else {
        status
    };
    let name_ok = signature::clean_name(&g.sig.name).is_some();
    let ok = matches!(preview, Some(Ok(_))) && name_ok && next.is_none();
    let label = loc.tr_owned(if has {
        "signature.save"
    } else {
        "signature.chalk"
    });
    let b = Button::new(&label)
        .primary()
        .icon(Icon::Check)
        .disabled(!ok);
    let bw = ui.button_width(&b);
    let br = Rect::new(c.right() - bw, y + 2.0, bw, 28.0);
    let hint = if !name_ok && problem.is_none() && next.is_none() {
        loc.tr_owned("signature.need_name")
    } else {
        status
    };
    ui.fonts.draw_wrapped(
        &hint,
        Rect::new(c.x, y, (br.x - c.x - 10.0).max(40.0), 32.0),
        &t.small().color(t.text_dim),
        Align::Left,
        Some(2),
    );
    let submit = resp.submitted && ok;
    if ui.button("sig_chalk", br, &b).clicked || submit {
        let cmd = sim::Command::ComposeSignature {
            base: g.sig.base.clone().unwrap_or_default(),
            jars: g.sig.jars.clone(),
            style: g.sig.style.unwrap_or(MiniGameKind::MilkFroth),
            name: g.sig.name.clone(),
        };
        match g.command(content, cmd) {
            Ok(()) => {
                // the name goes up on the board in chalk
                cx.audio.play_sfx_vol(crate::audio::Sfx::Chalk, 0.7);
                g.sig.back_to_book = false;
                g.close_signature();
            }
            Err(e) => super::panels::command_error(g, &loc, &e),
        }
    }
}

fn problem_text(loc: &Locale, e: &sim::CommandError, jars: &[String]) -> String {
    let d = signature::data();
    match e {
        sim::CommandError::Locked => loc.tr_owned("signature.not_ready"),
        sim::CommandError::Invalid(m) if m.starts_with("one of") => {
            loc.tr_owned("signature.one_of")
        }
        sim::CommandError::Invalid(m) if m.contains("style") => {
            loc.tr_owned("signature.need_style")
        }
        _ if jars.len() < d.jars.0 || jars.len() > d.jars.1 => loc.tr_owned("signature.need_jars"),
        _ => loc.tr_owned("signature.need_jars"),
    }
}

/// Esc closes the card (consumed). True when the card had the keyboard.
pub fn hotkeys(g: &mut GameScreen, ui: &mut Ui) -> bool {
    if !g.sig.open {
        return false;
    }
    if ui.esc() || crate::settings::keys::pressed(ui, crate::settings::keys::Action::Book) {
        g.close_signature();
    }
    true
}

// ───────────────────────── the chalkboard by the door ─────────────────────────

/// Where the board's feet stand (world px) and which way it leans off the door (−1 left,
/// +1 right, 0 centred): on its tile by the door ([`World::signature_board_tile`], cached
/// on the grid's version), its near edge on the tile's edge so the wide board never hangs
/// over the doorway; else — nothing by the door is free — at the left end of the counter,
/// as before 0.3.1.
pub fn board_feet(g: &mut GameScreen, content: &Content) -> Option<(Vec2, f32)> {
    let v = g.world.grid().version;
    let tile = match g.sig.board_at {
        Some((ver, t)) if ver == v => t,
        _ => {
            let t = g.world.signature_board_tile(content);
            g.sig.board_at = Some((v, t));
            t
        }
    };
    match tile {
        Some((x, y)) => {
            let door = g
                .world
                .grid()
                .door_tiles()
                .into_iter()
                .min_by_key(|d| sim::grid::chebyshev(*d, (x, y)));
            let side = door.map_or(0.0, |d| (x - d.0).signum() as f32);
            Some((
                vec2((x as f32 + 0.5) * TILE, (y as f32 + 1.0) * TILE - 10.0),
                side,
            ))
        }
        None => super::scene_fx::counter_span(&g.world, content)
            .map(|(x0, _, front)| (vec2(x0 - 1.8 * TILE, front + 6.0), 0.0)),
    }
}

/// How far (UI px) the board's centre shifts off its tile, away from the door (`side`):
/// a board wider than its tile (`tile` UI px) reaches away from the door, and its near edge
/// keeps a small gap from the tile's door-side edge so the frame never touches the door's
/// jamb or the sign over it (seen zoomed out at 1280x720, where the board is ~4 tiles wide).
fn board_lean(side: f32, bw: f32, tile: f32) -> f32 {
    let over = bw / 2.0 - tile / 2.0;
    if side == 0.0 || over <= 0.0 {
        return 0.0;
    }
    side * (over + (0.3 * tile).max(8.0))
}

/// The board's size and place this frame: its feet in the world (leaning off the door),
/// the scale `k` of its face (UI px per design px) and `zl` (UI px per world px).
#[derive(Debug, Clone, Copy)]
struct BoardLayout {
    feet: Vec2,
    zl: f32,
    k: f32,
}

impl BoardLayout {
    fn bw(&self) -> f32 {
        108.0 * self.k
    }
    fn bh(&self) -> f32 {
        62.0 * self.k
    }
    fn legs(&self) -> f32 {
        12.0 * self.k
    }
    /// The face and the legs (UI px), with the feet at `feet` (UI px).
    fn ui_rect(&self, feet: Vec2) -> Rect {
        let (bw, bh, legs) = (self.bw(), self.bh(), self.legs());
        Rect::new(feet.x - bw / 2.0, feet.y - legs - bh, bw, bh + legs)
    }
}

/// The scale of the board's face: life size when zoomed in (~1.6 tiles wide), never smaller
/// than readable when zoomed out — but, as a thing standing in the café, never taller than
/// [`BOARD_MAX_H`] (zoomed far out, or at a large UI scale, it used to rise over the back
/// wall into the street). Settings → Text size leaves it alone: its chalk is laid out to
/// fit the slate, and the tooltip carries the name in UI text.
fn board_k(zl: f32) -> f32 {
    (zl * 1.6).clamp(1.0, 2.0).min(BOARD_MAX_H * zl / 74.0)
}

/// The board's tallest (face and legs, world px): it keeps below the top of the wall it
/// leans on (the back wall's top is ~2.3 tiles above the feet of a board on the first row).
const BOARD_MAX_H: f32 = 2.2 * TILE;

/// Where and how big the board stands this frame; `None` while it isn't shown (no house
/// drink yet, a scene, the walk home, the viewfinder, the night's summary).
fn board_layout(g: &mut GameScreen, ui: &Ui, content: &Content) -> Option<BoardLayout> {
    g.world.signature()?;
    if g.player.is_playing() || g.walk.is_open() || g.photo.is_open() || g.summary.is_some() {
        return None;
    }
    let (at, side) = board_feet(g, content)?;
    let zl = g.cam.zoom / ui.scale();
    let k = board_k(zl);
    // (wider than its tile: it reaches away from the door, not over the doorway)
    let lean = board_lean(side, 108.0 * k, TILE * zl);
    Some(BoardLayout {
        feet: at + vec2(lean / zl, 0.0),
        zl,
        k,
    })
}

/// The board's face drawn once into a texture (crisp chalk at the screen's resolution) and
/// then stood in the café like a floor piece: it sorts with the people, the bar and the
/// furniture by its feet (it used to be painted over everything in the UI pass — over a
/// guest walking past it and over the bar's rail).
#[derive(Clone, Default)]
pub struct BoardCache {
    layer: Option<Rc<std::cell::RefCell<crate::render::StaticLayer>>>,
    /// What the world pass draws this frame ([`prepare_board`] → [`push_board`]).
    pub draw: Option<BoardDraw>,
}

impl std::fmt::Debug for BoardCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BoardCache")
            .field("draw", &self.draw.as_ref().map(|d| d.rect))
            .finish()
    }
}

/// One frame of the board in the world: its texture, where it goes (world px), its feet and
/// the soft glow just after it was chalked (0..1).
#[derive(Clone)]
pub struct BoardDraw {
    tex: Texture2D,
    rect: Rect,
    feet: Vec2,
    shadow: Vec2,
    glow: f32,
}

/// The texture's design-px size per `k`: the face, the legs and a little room for them.
fn face_size(k: f32) -> Vec2 {
    vec2(108.0 * k, (62.0 + 12.0 + 2.0) * k)
}

/// Before the world pass: (re)draws the board's face into its texture when what it shows
/// changed, and sets what the world pass stands in the café this frame.
pub fn prepare_board(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    let content = cx.content;
    let loc = cx.loc;
    g.scene.steady_light.clear();
    g.scene.shade_free.clear();
    let Some(l) = board_layout(g, ui, content) else {
        g.sig.board.draw = None;
        return;
    };
    let Some(d) = g.world.signature().cloned() else {
        g.sig.board.draw = None;
        return;
    };
    let name = shown_name(loc.i18n, loc.lang, &d.name);
    let price = g.world.price_of(content, &d.def.base_item) + d.def.price_add;
    let own_hand = g
        .world
        .story()
        .vars
        .get("karolina_way")
        .is_some_and(|v| v == "own");
    // the texture is laid out a little larger than shown (k in steps of ⅛), so a zoom
    // doesn't redraw it every frame
    let kq = (l.k * 8.0).ceil() / 8.0;
    let px = ui.scale() * macroquad::miniquad::window::dpi_scale();
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (
            &name,
            price,
            own_hand,
            d.made_night,
            loc.lang.code(),
            kq.to_bits(),
            px.to_bits(),
        )
            .hash(&mut h);
        h.finish()
    };
    let layer = g
        .sig
        .board
        .layer
        .get_or_insert_with(|| {
            Rc::new(std::cell::RefCell::new(crate::render::StaticLayer::new()))
        })
        .clone();
    let size = face_size(kq);
    layer.borrow_mut().build_keyed(
        key,
        Rect::new(0.0, 0.0, size.x, size.y),
        px,
        || paint_face(ui, &loc, &name, price, own_hand, d.made_night, kq),
    );
    let Some(tex) = layer.borrow().texture() else {
        g.sig.board.draw = None;
        return;
    };
    // shown at `k`, from the texture laid out at `kq`
    let shown = face_size(l.k) / l.zl;
    let rect = Rect::new(
        l.feet.x - shown.x / 2.0,
        l.feet.y - (l.bh() + l.legs()) / l.zl,
        shown.x,
        shown.y,
    );
    let glow = g
        .sig
        .chalked_at
        .map_or(0.0, |at| (1.0 - (g.time - at) / 2.5).clamp(0.0, 1.0));
    // the face reads as chalk on slate, not lit by the night (the legs stay in it)
    let face = Rect::new(rect.x, rect.y, rect.w, l.bh() / l.zl);
    g.scene.steady_light.clear();
    g.scene.steady_light.push(face);
    g.scene.shade_free = shade_free(face, g.panel == Some(super::Panel::Build));
    g.sig.board.draw = Some(BoardDraw {
        tex,
        rect,
        feet: l.feet,
        shadow: vec2(l.bw() * 0.42, 3.0 * l.k) / l.zl,
        glow,
    });
}

/// Where no pendant lamp's shade may hang over the board's face `face`: on it while the
/// café is running, nowhere in build mode (the player must see the lamp they place or move).
fn shade_free(face: Rect, building: bool) -> Vec<Rect> {
    if building {
        Vec::new()
    } else {
        vec![face]
    }
}

/// Stands the board in the café's depth order (the world pass's queue): by its feet, so a
/// guest in front of it covers it and one behind it is covered.
pub fn push_board(q: &mut crate::render::RenderQueue, b: &BoardDraw) {
    let b = b.clone();
    q.push_custom(b.feet.y, move || {
        draw_ellipse(
            b.feet.x,
            b.feet.y + 0.5,
            b.shadow.x,
            b.shadow.y,
            0.0,
            Color::new(0.0, 0.0, 0.0, 0.25),
        );
        draw_texture_ex(
            &b.tex,
            b.rect.x,
            b.rect.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(b.rect.size()),
                // (`StaticLayer` writes its texture upside down to the world)
                flip_y: true,
                ..Default::default()
            },
        );
        // a soft glow just after it was chalked
        if b.glow > 0.0 {
            let face = b.rect.h * 62.0 / 76.0;
            crate::ui::draw::glow_circle(
                vec2(b.rect.center().x, b.rect.y + face / 2.0),
                b.rect.w * 0.7,
                Color::new(1.0, 0.85, 0.55, 0.35 * b.glow),
            );
        }
    });
}

/// The board's face, legs and chalk in design px × `k`, its top-left at the origin (drawn
/// into the board's texture).
fn paint_face(
    ui: &mut Ui,
    loc: &Locale,
    name: &str,
    price: u32,
    own_hand: bool,
    made_night: u32,
    k: f32,
) {
    let (bw, bh, legs) = (108.0 * k, 62.0 * k, 12.0 * k);
    let r = Rect::new(0.0, 0.0, bw, bh);
    // the A-frame legs and the frame
    let wood = Color::from_hex(0x8a5a35);
    let wood_d = Color::from_hex(0x5e3b22);
    line(
        vec2(r.x + 10.0 * k, r.bottom() - 2.0),
        vec2(r.x + 4.0 * k, r.bottom() + legs),
        3.0 * k,
        wood_d,
    );
    line(
        vec2(r.right() - 10.0 * k, r.bottom() - 2.0),
        vec2(r.right() - 4.0 * k, r.bottom() + legs),
        3.0 * k,
        wood_d,
    );
    fill_rrect(r, 4.0 * k, wood);
    let slate = r.inset(4.0 * k);
    fill_rrect(
        slate,
        2.5 * k,
        crate::ui::draw::Paint::vertical(
            slate,
            Color::from_hex(0x2b3532),
            Color::from_hex(0x1d2523),
        ),
    );
    // chalk dust
    for i in 0..7 {
        let fx = ((i * 7919 + made_night as usize * 31) % 1000) as f32 / 1000.0;
        let fy = ((i * 104_729) % 1000) as f32 / 1000.0;
        let p = vec2(slate.x + fx * slate.w, slate.y + fy * slate.h);
        line(
            p,
            p + vec2(6.0 * k, -1.5 * k),
            1.0 * k,
            Color::new(1.0, 1.0, 1.0, 0.05),
        );
    }
    let chalk = Color::new(0.96, 0.95, 0.9, 0.93);
    let inner = slate.inset_xy(6.0 * k, 4.0 * k);
    // the head line
    let hs = TextStyle::new(8.5 * k, Weight::SemiBold, with_a(chalk, 0.62)).tracking(0.6 * k);
    ui.fonts.draw_in(
        &loc.tr("signature.board.head").to_uppercase(),
        Rect::new(inner.x, inner.y, inner.w, 11.0 * k),
        &hs,
        Align::Center,
    );
    // the name, handwritten, up to two lines
    let ps = TextStyle::new(10.5 * k, Weight::SemiBold, Color::new(1.0, 0.8, 0.45, 0.95));
    let name_box = Rect::new(
        inner.x,
        inner.y + 12.0 * k,
        inner.w,
        inner.h - 12.0 * k - 13.0 * k,
    );
    let mut size = 13.0 * k;
    let ns = loop {
        let st = TextStyle::new(size, Weight::SemiBold, chalk).line_height(1.05);
        let lines = ui.fonts.wrap(name, name_box.w - size * 0.2, &st).len();
        if (lines as f32) * st.line_h() <= name_box.h + 1.0 || size <= 9.5 * k {
            break st;
        }
        size -= 0.5;
    };
    let lines = ui
        .fonts
        .wrap(name, name_box.w - ns.size * 0.2, &ns)
        .len()
        .clamp(1, 2);
    let lh = lines as f32 * ns.line_h();
    let nb = Rect::new(
        name_box.x,
        name_box.y + (name_box.h - lh) / 2.0,
        name_box.w,
        lh,
    );
    // K2 (karolina_not_lida): "Do it my way" chalks the board in Karolina's own square
    // capitals; otherwise it stays in Lida's slanted hand
    if own_hand {
        ui.fonts
            .draw_fit(&name.to_uppercase(), nb, &ns, Align::Center, 0.8);
    } else {
        crate::ui::handson::draw_handwritten_block(ui, name, nb, &ns, Align::Center, 2);
    }
    // the price, with a tiny chalk cup on its left (the price keeps clear of the cup)
    let pr = Rect::new(inner.x, inner.bottom() - 12.0 * k, inner.w, 12.0 * k);
    let cup = 9.0 * k;
    ui.fonts.draw_in(
        &format_money(loc.lang, price as i64),
        Rect::new(pr.x + cup + 4.0 * k, pr.y, pr.w - 2.0 * (cup + 4.0 * k), pr.h),
        &ps,
        Align::Center,
    );
    crate::ui::draw_icon(
        Icon::Cup,
        vec2(pr.x + 8.0 * k, pr.center_y()),
        cup,
        with_a(chalk, 0.7),
    );
    stroke_rrect(slate, 2.5 * k, 1.0, Color::new(0.0, 0.0, 0.0, 0.35));
}

/// The house drink chalked on a little A-frame board just inside the door, like a
/// sidewalk board. The world pass draws it in its place ([`push_board`]); here, in the UI
/// pass, it only listens: hover shows the tastes, a click opens the card.
pub fn board(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    let content = cx.content;
    let loc = cx.loc;
    if g.sig.board.draw.is_none() {
        return;
    }
    let Some(d) = g.world.signature().cloned() else {
        return;
    };
    let Some(l) = board_layout(g, ui, content) else {
        return;
    };
    let hit = l.ui_rect(super::hud::world_to_ui(g, ui, l.feet));
    let s = ui.screen();
    if hit.right() < 0.0 || hit.x > s.w || hit.bottom() < 0.0 || hit.y > s.h {
        return;
    }
    // hover: what it is; a click opens the card (no world click under it)
    if g.panel.is_none() && !g.hands.overlay() && !g.sig.open {
        let name = shown_name(loc.i18n, loc.lang, &d.name);
        ui.region(hit);
        let id = ui.id("sig_board");
        let resp = ui.interact(id, hit);
        let tags: Vec<String> = d.def.tags.iter().map(|t| loc.tr_owned(&t.key())).collect();
        let tip = format!(
            "«{}» · {} · {}",
            name,
            tags.join(", "),
            loc.tr("recipe.r_signature.desc")
        );
        ui.tooltip(&resp, &tip);
        if resp.clicked {
            g.open_signature(content);
            g.sig.name = name;
            g.sig.back_to_book = false;
        }
    }
}

#[cfg(test)]
mod board_tests {
    use super::*;

    #[test]
    fn the_board_is_readable_but_never_taller_than_its_wall() {
        // zoomed in: life size, up to twice the design size
        assert_eq!(board_k(1.0), 1.6);
        assert_eq!(board_k(3.0), 2.0);
        // zoomed out: the readable floor …
        assert_eq!(board_k(0.6), 1.0);
        // … until the board would stand taller than its wall
        for zl in [0.2, 0.35, 0.44, 0.6, 0.8, 1.0, 2.0] {
            let h = 74.0 * board_k(zl) / zl;
            assert!(h <= BOARD_MAX_H + 0.01, "zl {zl}: {h} world px tall");
        }
        assert!(board_k(0.44) < 1.0);
    }
}

// ───────────────────────── screenshot scenes ─────────────────────────

/// `SHIFTELLA_SCENE=signature_compose` (the card on the day of night 7, half filled) and
/// `signature_board` (night 8 at 00:30 with a drink chalked on the board).
pub fn scene_setup(g: &mut GameScreen, content: &Rc<Content>, loc: &Locale, name: &str) {
    let lang_name = loc.tr_owned("signature.suggest.1");
    match name {
        "signature_compose" => {
            g.summary = None;
            g.open_signature(content);
            g.sig.base = Some("cocoa".into());
            g.sig.style = Some(MiniGameKind::MilkFroth);
            g.sig.jars = vec!["milk".into(), "spice".into()];
            g.sig.name = std::env::var("SHIFTELLA_SIG_NAME").unwrap_or(lang_name);
        }
        _ => {
            let name = std::env::var("SHIFTELLA_SIG_NAME").unwrap_or(lang_name);
            let _ = g.command(
                content,
                sim::Command::ComposeSignature {
                    base: "cocoa".into(),
                    jars: vec!["milk".into(), "spice".into()],
                    style: MiniGameKind::MilkFroth,
                    name,
                },
            );
            g.drain_and_handle(content, Some(loc));
        }
    }
}

/// Builds the package-I screenshot scenes (`SHIFTELLA_SCENE`): `signature_compose` (the day
/// of night 7, the card half filled), `signature_board` (night 8, 00:30, the board by the
/// door), `photo_mode` (the viewfinder up), `photo_print` (a print developing) and
/// `journal_photos` (the day of night 9, extra photos on nights 3, 5 and 7; `SHIFTELLA_OPEN`
/// enlarges a slot, `SHIFTELLA_SHOWN` picks its photo). `SHIFTELLA_SIG_NAME` names the drink.
pub fn scene(
    content: &Rc<Content>,
    loc: &Locale,
    name: &str,
    night: Option<u32>,
    minute: Option<i32>,
) -> GameScreen {
    let n = night.unwrap_or(match name {
        "signature_compose" => 7,
        "journal_photos" => 9,
        _ => 8,
    });
    let m = minute.unwrap_or(150);
    let mut g = GameScreen::new_story(content, "cozy", true);
    match name {
        "signature_compose" => {
            g.fast_forward(content, loc, n, None, n > 1);
            // the scene shows a first drink, whatever the fast-forward's player did
            g.world.sig.drink = None;
            scene_setup(&mut g, content, loc, name);
        }
        "signature_board" => {
            g.fast_forward(content, loc, n, None, n > 1);
            g.world.sig.drink = None;
            scene_setup(&mut g, content, loc, name);
            g.fast_forward(content, loc, n, Some(m), n > 1);
        }
        "signature_order" => {
            // a stranger asks for it by name: the order card with the drink's chip
            g.fast_forward(content, loc, n, None, n > 1);
            g.world.sig.drink = None;
            scene_setup(&mut g, content, loc, "signature_board");
            g.fast_forward(content, loc, n, Some(minute.unwrap_or(20)), n > 1);
            let by_name = |g: &GameScreen| {
                g.hands.order.as_ref().is_some_and(|o| {
                    g.world
                        .order_kind(o.guest)
                        .and_then(|k| k.wish())
                        .is_some_and(|w| w == "house_special")
                })
            };
            for _ in 0..12 {
                for p in g.world.parties.iter_mut() {
                    if p.regular.is_none() && p.wish_open && p.order_kind.wish().is_some() {
                        p.order_kind = sim::OrderKind::Wish {
                            wish: "house_special".into(),
                        };
                    }
                }
                g.play_headless(content, loc, 40.0, &by_name);
                if by_name(&g) {
                    break;
                }
                g.hands.order = None;
            }
            // the autoplayer would brew it at once: hold the card
            g.hands.autoplay = None;
        }
        "photo_mode" | "photo_print" => {
            g.fast_forward(content, loc, n, Some(m), n > 1);
            super::photo_mode::scene_setup(&mut g, content, loc, name);
        }
        _ => {
            for (night, shots) in [(3u32, 2u32), (5, 3), (7, 1)] {
                if night >= n {
                    break;
                }
                g.fast_forward(content, loc, night, Some(m), night > 1);
                let k = g.world.karolina().map(|k| k.pos).unwrap_or((960.0, 500.0));
                for i in 0..shots {
                    let _ = g.command(
                        content,
                        sim::Command::TakePhoto {
                            focus: (k.0 - 200.0 + i as f32 * 180.0, k.1 - 120.0),
                            width: 9.0 * TILE,
                        },
                    );
                }
            }
            g.fast_forward(content, loc, n, None, n > 1);
            g.panel = Some(super::Panel::Journal);
            let env = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<usize>().ok());
            g.photos.journal.page = env("SHIFTELLA_PAGE").unwrap_or(0);
            if let Some(o) = env("SHIFTELLA_OPEN") {
                g.photos.journal.open = Some(o);
                g.photos.journal.shown = env("SHIFTELLA_SHOWN").unwrap_or(0);
            }
        }
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;

    #[test]
    fn a_lamp_over_the_board_hides_only_outside_build_mode() {
        let face = Rect::new(10.0, 20.0, 80.0, 50.0);
        assert_eq!(shade_free(face, false), vec![face]);
        assert!(shade_free(face, true).is_empty());
    }

    fn content() -> Rc<Content> {
        let root = env!("CARGO_MANIFEST_DIR");
        Rc::new(Content::load(&format!("{root}/assets/data")).expect("content"))
    }

    fn i18n() -> I18n {
        let root = env!("CARGO_MANIFEST_DIR");
        crate::settings::load_i18n(&format!("{root}/assets/i18n")).expect("i18n")
    }

    /// A story game on the day of night 6 (cutscenes done).
    fn day6(c: &Rc<Content>, i: &I18n) -> GameScreen {
        let loc = Locale::new(i, Lang::En);
        let mut g = GameScreen::new_story(c, "cozy", true);
        g.fast_forward(c, &loc, 6, None, false);
        g.world.sig.drink = None;
        g
    }

    #[test]
    fn the_players_name_shows_wherever_the_recipe_and_the_wishes_do() {
        let c = content();
        let mut i = i18n();
        let mut g = day6(&c, &i);
        sync_i18n(&mut i, &g.world, &c);
        assert_eq!(i.tr(Lang::En, "recipe.r_signature.name"), "The house drink");
        g.command(
            &c,
            sim::Command::ComposeSignature {
                base: "cocoa".into(),
                jars: vec!["milk".into(), "spice".into()],
                style: MiniGameKind::MilkFroth,
                name: "Ночь в Голешовицах".into(),
            },
        )
        .unwrap();
        sync_i18n(&mut i, &g.world, &c);
        // (typed by the player, so the same in every language; a picked name idea follows
        // the language: `a_picked_name_idea_follows_the_language_a_typed_name_stays`)
        for lang in Lang::ALL {
            assert_eq!(i.tr(lang, "recipe.r_signature.name"), "Ночь в Голешовицах");
            let line = i.tr(lang, "wish.house_special");
            assert!(line.contains("Ночь в Голешовицах"), "{lang:?}: {line}");
            assert!(!line.contains('{'), "{lang:?}: {line}");
            let mirek = i.tr(lang, "wish.mirek.house_special");
            assert!(mirek.contains("Ночь в Голешовицах"), "{lang:?}: {mirek}");
            let desc = i.tr(lang, "recipe.r_signature.desc");
            assert!(!desc.contains('{') && desc.len() > 5, "{lang:?}: {desc}");
        }
        // a world without the drink clears the layer again
        let other = GameScreen::new_story(&c, "cozy", true);
        sync_i18n(&mut i, &other.world, &c);
        assert_eq!(i.tr(Lang::En, "recipe.r_signature.name"), "The house drink");
        assert_eq!(
            i.tr(Lang::Cs, "wish.house_special"),
            "Tu specialitu z tabule, prosím."
        );
    }

    #[test]
    fn the_board_stands_by_the_door_not_in_front_of_the_counter() {
        let c = content();
        let i = i18n();
        let mut g = day6(&c, &i);
        g.command(
            &c,
            sim::Command::ComposeSignature {
                base: "cocoa".into(),
                jars: vec!["milk".into(), "spice".into()],
                style: MiniGameKind::MilkFroth,
                name: "Lídin čaj".into(),
            },
        )
        .unwrap();
        let (feet, side) = board_feet(&mut g, &c).expect("a place");
        let tile = g.world.signature_board_tile(&c).expect("by the door");
        // beside the door, and it reaches away from it
        let dx = g.world.grid().door_tiles()[0].0;
        assert_eq!(side, (tile.0 - dx).signum() as f32);
        assert_ne!(side, 0.0, "beside the door, not in front of it");
        let door = g.world.grid().door_tiles();
        let near = door.iter().any(|d| {
            let dc = vec2((d.0 as f32 + 0.5) * TILE, (d.1 as f32 + 0.5) * TILE);
            dc.distance(feet) < 2.0 * TILE
        });
        assert!(near, "the board's feet {feet:?} stand by the door {door:?}");
        // its feet on its own tile, not on the door's
        let ft = (
            (feet.x / TILE).floor() as i32,
            (feet.y / TILE).floor() as i32,
        );
        assert_eq!(ft, tile);
        // far from the counter's left end, where it stood mid-floor in 0.3.0
        let (x0, _, front) = crate::screens::game::scene_fx::counter_span(&g.world, &c).unwrap();
        assert!(feet.distance(vec2(x0 - 1.8 * TILE, front + 6.0)) > 4.0 * TILE);
        // a cached spot follows the furniture: a plant there moves the board along
        g.world.econ.money = 1_000_000;
        g.command(
            &c,
            sim::Command::PlaceFurniture {
                def: "plant_tall".into(),
                x: tile.0,
                y: tile.1,
                rot: 0,
            },
        )
        .unwrap();
        let (moved, _) = board_feet(&mut g, &c).unwrap();
        assert_ne!(moved, feet);
    }

    #[test]
    fn a_wide_board_keeps_a_gap_from_the_door() {
        // zoomed out: the board (108 px) is far wider than its tile (24 px)
        for side in [-1.0f32, 1.0] {
            let (bw, tile) = (108.0, 24.0);
            let c = board_lean(side, bw, tile);
            // the near edge (towards the door) stays clear of the tile's door-side edge
            let near = if side < 0.0 { c + bw / 2.0 } else { c - bw / 2.0 };
            let edge = side * -tile / 2.0;
            assert!((near - edge) * side >= 8.0, "side {side}: near {near} edge {edge}");
        }
        // zoomed in, a board no wider than its tile stays on it; in front of the door: centred
        assert_eq!(board_lean(1.0, 108.0, 120.0), 0.0);
        assert_eq!(board_lean(0.0, 108.0, 24.0), 0.0);
    }

    #[test]
    fn a_picked_name_idea_follows_the_language_a_typed_name_stays() {
        let c = content();
        let mut i = i18n();
        // picked in UA, played on in RU: the play-test's «Вокзальний кіт»
        assert_eq!(shown_name(&i, Lang::Ru, "Вокзальний кіт"), "Вокзальный кот");
        assert_eq!(shown_name(&i, Lang::En, "Вокзальний кіт"), "Station Cat");
        assert_eq!(
            shown_name(&i, Lang::Cs, " Вокзальний кіт "),
            "Nádražní kočka"
        );
        // the player-bot's Czech pick on a dev jump
        assert_eq!(
            shown_name(&i, Lang::Ru, "Holešovická noc"),
            "Голешовицкая ночь"
        );
        // the Sandbox's idea in place of «Holešovice Night» follows the language too
        assert_eq!(
            shown_name(&i, Lang::Cs, "Ночь на перроне"),
            "Noc na peróně"
        );
        assert_eq!(idea_key(1, true), SANDBOX_IDEA);
        assert_eq!(idea_key(1, false), "signature.suggest.1");
        assert_eq!(idea_key(2, true), "signature.suggest.2");
        // typed by the player: as typed, whatever the language
        assert_eq!(shown_name(&i, Lang::Ru, "Mamin čaj"), "Mamin čaj");
        assert_eq!(
            shown_name(&i, Lang::En, "Вокзальний кіт!"),
            "Вокзальний кіт!"
        );
        // the whole game follows: the recipe name, the wish lines, the line under it
        let mut g = day6(&c, &i);
        g.command(
            &c,
            sim::Command::ComposeSignature {
                base: "linden".into(),
                jars: vec!["milk".into(), "honey".into()],
                style: MiniGameKind::TeaSteep,
                name: "Вокзальний кіт".into(),
            },
        )
        .unwrap();
        sync_i18n(&mut i, &g.world, &c);
        assert_eq!(i.tr(Lang::Ru, "recipe.r_signature.name"), "Вокзальный кот");
        assert_eq!(i.tr(Lang::Uk, "recipe.r_signature.name"), "Вокзальний кіт");
        assert_eq!(i.tr(Lang::En, "recipe.r_signature.name"), "Station Cat");
        assert!(
            i.tr(Lang::Ru, "wish.house_special")
                .contains("Вокзальный кот")
        );
        // "{base} — {jars}": the base's and the jars' names in that language
        let desc = i.tr(Lang::Ru, "recipe.r_signature.desc");
        assert!(desc.starts_with("Липовый чай — молоко, мёд"), "{desc}");
        let desc = i.tr(Lang::En, "recipe.r_signature.desc");
        assert!(desc.starts_with("Linden tea with milk, honey"), "{desc}");
        // the card opened from the board offers it in the player's language
        let loc = Locale::new(&i, Lang::Ru);
        g.open_signature(&c);
        g.sig.name = shown_name(loc.i18n, loc.lang, &g.sig.name);
        assert_eq!(g.sig.name, "Вокзальный кот");
    }

    #[test]
    fn the_card_prefills_from_the_drink_and_toasts_follow_the_events() {
        let c = content();
        let i = i18n();
        let loc = Locale::new(&i, Lang::Cs);
        let mut g = day6(&c, &i);
        g.open_signature(&c);
        assert!(g.sig.open);
        assert!(g.sig.base.is_some() && g.sig.style.is_some());
        assert!(g.overlay_open(), "the card slows the night like the book");
        g.close_signature();
        assert!(!g.sig.open);
        g.notices.clear();
        g.command(
            &c,
            sim::Command::ComposeSignature {
                base: "coffee".into(),
                jars: vec!["milk".into(), "honey".into()],
                style: MiniGameKind::LatteArt,
                name: "Lídin čaj".into(),
            },
        )
        .unwrap();
        g.drain_and_handle(&c, Some(&loc));
        assert!(g.notices.iter().any(|n| matches!(n,
            super::super::Notice::Toast { title, .. } if title.contains("Lídin čaj"))));
        assert!(g.sig.chalked_at.is_some());
        g.open_signature(&c);
        assert_eq!(g.sig.name, "Lídin čaj");
        assert_eq!(g.sig.base.as_deref(), Some("coffee"));
        assert_eq!(g.sig.jars, vec!["milk".to_string(), "honey".to_string()]);
        assert_eq!(g.sig.style, Some(MiniGameKind::LatteArt));
    }
}
