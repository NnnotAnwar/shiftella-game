//! «Lida's café, restored» (`sim::restore`): a compact panel opened from the day card —
//! six restoration projects as small cards (what it is, a line about grandma Lida, how long,
//! what it gives), one tap to start, the same day's Undo, no confirm popups. Also the game
//! screen's reactions to the projects' events (toasts, the one-time line).

use std::rc::Rc;

use macroquad::prelude::*;

use super::world_view::sim;
use super::{Ctx, GameScreen, Panel};
use crate::content::Content;
use crate::content::build::RestoreLook;
use crate::i18n::{format_decimal, format_money};
use crate::settings::Locale;
use crate::ui::draw::{fill_rrect, with_a};
use crate::ui::{Align, Button, Glass, Icon, RectExt, ToastKind, Ui, draw_icon};
use sim::{AgentRef, RestoreCard, RestoreStatus, RestoreView, SimEvent};

/// The panel width (the café stays visible around it).
const W: f32 = 640.0;
/// A project card's height (at the normal text size): the title, three lines of the story
/// (QA 2026-12-17: two lines cut the longer ones in every language) and the bottom row.
const CARD_H: f32 = 120.0;
/// The most lines a project's story gets on its card.
const DESC_LINES: usize = 3;
/// «A gift to the town»'s row when it is a single line (not yet offered, or finished).
const TOWN_SLIM_H: f32 = 30.0;
/// Its header over the current stage's card.
const TOWN_HEAD_H: f32 = 24.0;

/// The icon of a project.
pub fn look_icon(look: RestoreLook) -> Icon {
    match look {
        RestoreLook::Photos => Icon::Camera,
        RestoreLook::Brass => Icon::Coffee,
        RestoreLook::Windows => Icon::Home,
        RestoreLook::Jukebox => Icon::Vinyl,
        RestoreLook::Parquet => Icon::Sparkle,
        RestoreLook::Clock => Icon::Clock,
        RestoreLook::Bench => Icon::Train,
        RestoreLook::Awning => Icon::Rain,
        RestoreLook::BookBox => Icon::Book,
    }
}

fn card_h() -> f32 {
    // a larger text size: taller cards (the title and two lines of the story)
    CARD_H + 22.0 * ((crate::ui::text::text_scale() - 1.0) / 0.3).max(0.0)
}

pub fn panel(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    let loc = cx.loc;
    let content = cx.content;
    let s = ui.screen();
    let w = (s.w - 24.0).min(W);
    let view = g.world.restorations(content);
    let cafe: Vec<RestoreCard> = view.cafe().cloned().collect();
    let rows = cafe.len().div_ceil(2).max(1) as f32;
    let ch = card_h();
    let gap = 8.0;
    // «A gift to the town» on top: the current stage's card while it runs, one line before
    // it is offered and once it is finished
    let town = view.town_current().cloned();
    let town_full = town.as_ref().is_some_and(|c| {
        view.town_done < view.town_total && !matches!(c.status, RestoreStatus::Locked { .. })
    });
    let town_h = match &town {
        None => 0.0,
        Some(_) if town_full => TOWN_HEAD_H + ch + gap,
        Some(_) => TOWN_SLIM_H + gap,
    };
    let h = 44.0 + 10.0 + town_h + rows * (ch + gap) + 4.0;
    let pr = Rect::new((s.w - w) / 2.0, 88.0, w, h.min(s.h - 160.0));
    g.anchors.push(("panel", pr));
    ui.region(pr);
    ui.glass(pr, &Glass::panel());
    let sub = loc.trf(
        "ui.restore.sub",
        &[
            ("done", &view.done.to_string()),
            ("total", &view.total.to_string()),
        ],
    );
    let (body, close) = ui.panel_header(pr, loc.tr("ui.restore.title"), None, Some(&sub));
    if close {
        g.panel = None;
        return;
    }
    let day = g.world.phase() == sim::Phase::Day;
    let c = body.inset_xy(12.0, 10.0);
    // a large UI scale and text size on a small screen: the cards scroll (the last row used
    // to be left out, so two projects could not be started at all)
    let content_h = town_h + rows * (ch + gap) - gap;
    let scrolls = content_h > c.h + 0.5;
    let full_w = c.w - if scrolls { 10.0 } else { 0.0 };
    let cw = (full_w - gap) / 2.0;
    let sa = ui.begin_scroll("restore_cards", c, content_h);
    if let Some(card) = &town {
        let r = Rect::new(c.x, sa.top(), full_w, town_h - gap);
        if sa.visible(r.y, r.h) {
            town_section(g, ui, cx, r, &view, card, town_full, day);
        }
    }
    let top = sa.top() + town_h;
    for (i, card) in cafe.iter().enumerate() {
        let (col, row) = ((i % 2) as f32, (i / 2) as f32);
        let r = Rect::new(c.x + col * (cw + gap), top + row * (ch + gap), cw, ch);
        if !sa.visible(r.y, r.h) {
            continue;
        }
        project_card(g, ui, cx, r, card, day);
    }
    ui.end_scroll(sa);
}

/// «A gift to the town»: a header (its name, the stage, a pip per stage) over the current
/// stage's card — or one line while it isn't offered yet / once it is finished.
#[allow(clippy::too_many_arguments)]
fn town_section(
    g: &mut GameScreen,
    ui: &mut Ui,
    cx: &mut Ctx,
    r: Rect,
    view: &RestoreView,
    card: &RestoreCard,
    full: bool,
    day: bool,
) {
    let t = ui.theme.clone();
    let loc = cx.loc;
    let finished = view.town_done >= view.town_total;
    let head = Rect::new(r.x, r.y, r.w, if full { TOWN_HEAD_H } else { r.h });
    if !full {
        ui.glass(head, &Glass::card());
        if finished {
            fill_rrect(head, 10.0, with_a(t.amber, 0.07));
        }
    }
    let pad = if full { 4.0 } else { 12.0 };
    let icol = if finished { t.amber } else { t.violet_400 };
    draw_icon(
        Icon::Heart,
        vec2(head.x + pad + 6.0, head.center_y()),
        12.0,
        icol,
    );
    // the right side: the state (one line) or the stage and its pips (the card)
    let right = if full {
        let stage = view.town().position(|c| c.id == card.id).unwrap_or(0) + 1;
        let txt = loc.trf(
            "ui.restore.town.stage",
            &[
                ("n", &stage.to_string()),
                ("total", &view.town_total.to_string()),
            ],
        );
        let st = t.micro().color(t.indigo_300);
        let pips = view.town_total as f32 * 12.0;
        let tw = ui.fonts.measure(&txt, &st).min(head.w * 0.4);
        let x = head.right() - pad - pips - 6.0 - tw;
        ui.fonts.draw_fit(
            &txt,
            Rect::new(x, head.y, tw + 1.0, head.h),
            &st,
            Align::Left,
            0.8,
        );
        for (i, c) in view.town().enumerate() {
            let p = vec2(
                head.right() - pad - pips + 6.0 + i as f32 * 12.0,
                head.center_y(),
            );
            let col = match c.status {
                RestoreStatus::Done { .. } => t.amber,
                RestoreStatus::InProgress { .. } => t.violet_400,
                _ => with_a(t.text_dim, 0.5),
            };
            draw_circle(p.x, p.y, 3.5, col);
        }
        tw + pips + 6.0
    } else {
        let (txt, icon, col) = match &card.status {
            _ if finished => (
                loc.tr_owned("ui.restore.town.finished"),
                Icon::Check,
                t.emerald_400,
            ),
            RestoreStatus::Locked { night } => (
                loc.trf("ui.restore.locked", &[("night", &night.to_string())]),
                Icon::Lock,
                t.text_disabled,
            ),
            RestoreStatus::TooLate => (
                loc.tr_owned("ui.restore.too_late"),
                Icon::Lock,
                t.text_disabled,
            ),
            _ => (String::new(), Icon::Lock, t.text_dim),
        };
        let st = t.micro().color(col);
        let tw = ui.fonts.measure(&txt, &st).min(head.w * 0.45);
        let x = head.right() - pad - tw;
        draw_icon(icon, vec2(x - 9.0, head.center_y()), 11.0, col);
        ui.fonts.draw_fit(
            &txt,
            Rect::new(x, head.y, tw + 1.0, head.h),
            &st,
            Align::Left,
            0.8,
        );
        tw + 18.0
    };
    let title = loc.tr_owned("ui.restore.town.title");
    let tr = Rect::new(
        head.x + pad + 18.0,
        head.y,
        (head.w - pad * 2.0 - 18.0 - right - 8.0).max(0.0),
        head.h,
    );
    let st = ui
        .fonts
        .fit_width(&title, tr.w, &t.small_medium().color(t.text));
    ui.fonts.draw_in(&title, tr, &st, Align::Left);
    if full {
        let cr = Rect::new(r.x, r.y + TOWN_HEAD_H, r.w, r.h - TOWN_HEAD_H);
        project_card(g, ui, cx, cr, card, day);
    }
}

fn project_card(
    g: &mut GameScreen,
    ui: &mut Ui,
    cx: &mut Ctx,
    r: Rect,
    p: &RestoreCard,
    day: bool,
) {
    let t = ui.theme.clone();
    let loc = cx.loc;
    let content = cx.content;
    let Some(def) = content.build.restore_project(&p.id) else {
        return;
    };
    let done = matches!(p.status, RestoreStatus::Done { .. });
    let locked = matches!(
        p.status,
        RestoreStatus::Locked { .. }
            | RestoreStatus::Needs { .. }
            | RestoreStatus::After { .. }
            | RestoreStatus::TooLate
    );
    ui.glass(r, &Glass::card());
    let resp = ui.interact(ui.id(("restore_card", p.id.as_str())), r);
    if done {
        fill_rrect(r, 10.0, with_a(t.amber, 0.07));
    } else if resp.hovered && !locked {
        fill_rrect(r, 10.0, Color::new(1.0, 1.0, 1.0, 0.04));
    }
    // the icon in a warm round tile, the name beside it
    let ic = vec2(r.x + 20.0, r.y + 19.0);
    draw_circle(
        ic.x,
        ic.y,
        12.0,
        with_a(if done { t.amber } else { t.violet }, 0.18),
    );
    let icol = if done {
        t.amber
    } else if locked {
        t.text_disabled
    } else {
        t.violet_400
    };
    draw_icon(look_icon(p.look), ic, 13.0, icol);
    let name = loc.tr_owned(&def.name_key());
    let title_r = Rect::new(r.x + 38.0, r.y + 9.0, r.w - 46.0, 20.0);
    let name_style = ui.fonts.fit_width(
        &name,
        title_r.w,
        &t.small_medium()
            .color(if locked { t.text_dim } else { t.text }),
    );
    ui.fonts.draw_in(&name, title_r, &name_style, Align::Left);
    // the bottom row: how long and what it gives · the state or the one tap
    let row = Rect::new(r.x + 12.0, r.bottom() - 32.0, r.w - 24.0, 24.0);
    let takes = loc.tr(if p.days >= 2 {
        "ui.restore.takes_2"
    } else {
        "ui.restore.takes_1"
    });
    let cozy = loc.trf(
        "ui.restore.cozy",
        &[("n", &format_decimal(loc.lang, p.coziness, 1))],
    );
    let facts = format!("{takes} · {cozy}");
    let state_text = |ui: &mut Ui, text: &str, icon: Icon, color: Color| {
        let st = t.micro().color(color);
        let tw = ui.fonts.measure(text, &st).min(row.w - 18.0);
        let x = row.right() - tw;
        draw_icon(icon, vec2(x - 9.0, row.center_y()), 11.0, color);
        ui.fonts.draw_fit(
            text,
            Rect::new(x, row.y, tw + 1.0, row.h),
            &st,
            Align::Left,
            0.8,
        );
        tw + 16.0
    };
    let used = match &p.status {
        RestoreStatus::Done { night } => state_text(
            ui,
            &loc.trf("ui.restore.done", &[("night", &night.to_string())]),
            Icon::Check,
            t.emerald_400,
        ),
        RestoreStatus::Locked { night } => state_text(
            ui,
            &loc.trf("ui.restore.locked", &[("night", &night.to_string())]),
            Icon::Lock,
            t.text_disabled,
        ),
        RestoreStatus::TooLate => state_text(
            ui,
            &loc.tr_owned("ui.restore.too_late"),
            Icon::Lock,
            t.text_disabled,
        ),
        RestoreStatus::After { id } => {
            let name = loc.tr_owned(&format!("restore.{id}.name"));
            state_text(
                ui,
                &loc.trf("ui.restore.town.after", &[("name", &name)]),
                Icon::Lock,
                t.text_disabled,
            )
        }
        RestoreStatus::Needs { def } => {
            let item = loc.tr_owned(&format!("furniture.{def}.name"));
            state_text(
                ui,
                &loc.trf("ui.restore.needs", &[("item", &item)]),
                Icon::Warning,
                t.amber,
            )
        }
        RestoreStatus::InProgress { ready, undo } => {
            let mut used = 0.0;
            let mut right = row.right();
            if *undo {
                let b = Button::new(loc.tr("ui.restore.undo"))
                    .ghost()
                    .icon(Icon::Undo);
                let bw = ui.button_width(&b).min(row.w * 0.4);
                let br = Rect::new(right - bw, row.y, bw, row.h);
                if ui.button(("restore_undo", p.id.as_str()), br, &b).clicked {
                    cancel(g, cx, &p.id);
                }
                used += bw + 6.0;
                right -= bw + 6.0;
            }
            let txt = loc.trf("ui.restore.in_progress", &[("night", &ready.to_string())]);
            let st = t.micro().color(t.amber);
            let tw = ui
                .fonts
                .measure(&txt, &st)
                .min(right - row.x - 16.0)
                .max(20.0);
            draw_icon(
                Icon::Build,
                vec2(right - tw - 9.0, row.center_y()),
                11.0,
                t.amber,
            );
            ui.fonts.draw_fit(
                &txt,
                Rect::new(right - tw, row.y, tw + 1.0, row.h),
                &st,
                Align::Left,
                0.75,
            );
            used + tw + 16.0
        }
        RestoreStatus::Available => {
            // the price on the one-tap button («Restore» in its tooltip): the facts beside it
            // stay readable in every language
            let price = format_money(loc.lang, p.price as i64);
            let afford = g.world.money() >= p.price as i64;
            let b = Button::new(&price)
                .primary()
                .icon(Icon::Sparkle)
                .disabled(!day || !afford);
            let bw = ui.button_width(&b).min(row.w * 0.5);
            let br = Rect::new(row.right() - bw, row.y, bw, row.h);
            let bresp = ui.button(("restore_start", p.id.as_str()), br, &b);
            ui.tooltip(
                &bresp,
                loc.tr(if day {
                    "ui.restore.start"
                } else {
                    "ui.restore.day_only"
                }),
            );
            if bresp.clicked {
                start(g, cx, &p.id);
            }
            bw + 8.0
        }
    };
    // the facts on the left, as much as the right side leaves. When «takes · cozy» would not
    // fit even shrunk (a large text size, a long language), the effect keeps its own line on
    // the row and «takes» moves up one line — the cozy gain is never cut to «…»
    let fr = Rect::new(row.x, row.y, (row.w - used).max(0.0), row.h);
    let fst = t.micro().color(if done { t.amber } else { t.indigo_300 });
    let floor = fst.scaled((fst.size * 0.8).max(9.0).min(fst.pt()) / fst.size);
    let split = fr.w > 40.0 && ui.fonts.measure(&facts, &floor) > fr.w;
    let lift = if split { fst.line_h() } else { 0.0 };
    if split {
        ui.fonts.draw_fit(
            takes,
            Rect::new(fr.x, fr.y - lift + 4.0, fr.w, lift),
            &fst,
            Align::Left,
            0.8,
        );
        ui.fonts.draw_fit(&cozy, fr, &fst, Align::Left, 0.8);
    } else if fr.w > 40.0 {
        ui.fonts.draw_fit(&facts, fr, &fst, Align::Left, 0.8);
    }
    // its line about grandma Lida (up to three lines of plain small text — it is prose, not
    // a label; a larger text size gives way first; a split facts row takes one line of it)
    let desc = loc.tr_owned(&def.desc_key());
    let dr = Rect::new(r.x + 12.0, r.y + 32.0, r.w - 24.0, r.h - 32.0 - 36.0 - lift);
    let ds = ui
        .fonts
        .fit_lines(&desc, dr, &t.small().color(t.text_dim), DESC_LINES);
    ui.fonts
        .draw_wrapped(&desc, dr, &ds, Align::Left, Some(DESC_LINES));
    ui.tooltip(&resp, &desc);
}

/// One tap: the craftsman is booked (and the toast says so).
fn start(g: &mut GameScreen, cx: &mut Ctx, id: &str) {
    let loc = cx.loc;
    match g.command(cx.content, sim::Command::Restore { id: id.to_string() }) {
        Ok(()) => {
            cx.audio.play_sfx_vol(crate::audio::Sfx::Footsteps, 0.8);
            let name = loc.tr_owned(&format!("restore.{id}.name"));
            g.toast(
                ToastKind::Success,
                Icon::Build,
                loc.trf("ui.restore.started", &[("name", &name)]),
                None,
            );
        }
        Err(e) => super::panels::command_error(g, &loc, &e),
    }
}

/// The same day's undo: the money comes back.
fn cancel(g: &mut GameScreen, cx: &mut Ctx, id: &str) {
    let loc = cx.loc;
    let refund = g
        .world
        .build_state()
        .restore
        .projects
        .get(id)
        .map_or(0, |p| p.paid);
    match g.command(
        cx.content,
        sim::Command::CancelRestore { id: id.to_string() },
    ) {
        Ok(()) => g.toast(
            ToastKind::Info,
            Icon::Undo,
            loc.trf(
                "ui.restore.cancelled",
                &[("money", &format_money(loc.lang, refund))],
            ),
            None,
        ),
        Err(e) => super::panels::command_error(g, &loc, &e),
    }
}

/// Opens / closes the panel (the day card's button).
pub fn toggle(g: &mut GameScreen) {
    // opened: the first-unlock glow on the planner row is done for today
    g.restore_seen = g.world.night();
    g.panel = if g.panel == Some(Panel::Restore) {
        None
    } else {
        Some(Panel::Restore)
    };
}

/// Karolina's one-time line on the first day a restoration can start (the log, the ticker).
pub fn hint_line(loc: &Locale) -> String {
    let who = loc.tr_owned("cast.player.name");
    format!("{who}: {}", loc.tr("ui.restore.hint"))
}

/// Karolina's line on the first day «A gift to the town» can start.
pub fn town_hint_line(loc: &Locale) -> String {
    let who = loc.tr_owned("cast.player.name");
    format!("{who}: {}", loc.tr("ui.restore.town.hint"))
}

/// The hint that holds the ticker while the Restore row glows: the town's on its first day,
/// else the restorations' (`row_glows`).
pub fn glow_hint(g: &GameScreen, loc: &Locale) -> (Icon, String) {
    if g.world.build_state().restore.town_hint_night == g.world.night() {
        (Icon::Heart, town_hint_line(loc))
    } else {
        (Icon::Sparkle, hint_line(loc))
    }
}

/// The planner's Restore row glows: the first-unlock day, until the panel is opened.
pub fn row_glows(g: &GameScreen) -> bool {
    let n = g.world.night();
    g.world.phase() == sim::Phase::Day
        && (g.world.build_state().restore.hint_night == n
            || g.world.build_state().restore.town_hint_night == n)
        && g.restore_seen != n
}

impl GameScreen {
    /// Toasts and the one-time line for the restorations' events (from `handle_event`).
    pub(super) fn restore_event(
        &mut self,
        content: &Rc<Content>,
        e: &SimEvent,
        loc: Option<&Locale>,
    ) {
        let Some(loc) = loc else { return };
        match e {
            SimEvent::RestoreFinished { id } => {
                let Some(def) = content.build.restore_project(id) else {
                    return;
                };
                let name = loc.tr_owned(&def.name_key());
                let key = if def.town {
                    "ui.restore.town.built"
                } else {
                    "ui.restore.finished"
                };
                let title = loc.trf(key, &[("name", &name)]);
                let mut cozy = loc.trf(
                    "ui.restore.cozy",
                    &[("n", &format_decimal(loc.lang, def.coziness, 1))],
                );
                // the town's last stage: the whole gift is done
                let view = self.world.restorations(content);
                if def.town && view.town_done >= view.town_total {
                    cozy = format!("{} · {cozy}", loc.tr("ui.restore.town.finished"));
                }
                self.push_ticker(look_icon(def.look), title.clone());
                self.toast(ToastKind::Success, look_icon(def.look), title, Some(cozy));
            }
            SimEvent::RestoreHint => {
                self.push_ticker(Icon::Sparkle, hint_line(loc));
            }
            SimEvent::TownGiftHint => {
                self.push_ticker(Icon::Heart, town_hint_line(loc));
            }
            SimEvent::RestoreVignette { id, speaker, agent } => {
                let Some(def) = content.build.restore_project(id) else {
                    return;
                };
                let own = speaker == "player";
                let text = loc.tr_owned(&if own { def.own_key() } else { def.line_key() });
                let who = if own {
                    loc.tr_owned("cast.player.name")
                } else {
                    loc.tr_owned(&format!("regular.{speaker}.name"))
                };
                self.push_ticker(look_icon(def.look), format!("{who}: {text}"));
                // a short card to read (the night holds for it, like a story line)
                self.read_card(look_icon(def.look), who, text.clone());
                if let Some(a @ (AgentRef::Guest(_) | AgentRef::Staff(_))) = agent
                    && self.bubble.as_ref().is_none_or(|b| !b.pinned)
                {
                    self.bubble = Some(super::Bubble {
                        agent: *a,
                        text,
                        talk: None,
                        pinned: false,
                        until: self.time + 6.0,
                    });
                }
            }
            _ => {}
        }
    }
}

/// `SHIFTELLA_SCENE=restore` (verification shots), `SHIFTELLA_RESTORE=`: `panel` (default;
/// the day of `night`, two projects done, one started today, the panel open), `planner` (the
/// same day, the panel closed), `work` (every project in progress, the night at `minute`),
/// `done` (all restored, the night at `minute`), `vignette` (all restored, the photos' line
/// on screen), `hint` (the first-unlock day: the log line and the glowing planner row; use
/// `SHIFTELLA_NIGHT=10`).
pub fn scene_setup(
    g: &mut GameScreen,
    content: &Rc<Content>,
    loc: &Locale,
    variant: &str,
    night: u32,
    minute: Option<i32>,
) {
    let ids: Vec<String> = content
        .build
        .restore
        .projects
        .iter()
        .map(|p| p.id.clone())
        .collect();
    g.summary = None;
    match variant {
        // the first-unlock day: Karolina's hint in the log, the planner row glowing
        "hint" => {
            g.world.debug_restore_hint();
            g.automation = false;
            for e in g.world.drain_events() {
                g.handle_event(content, e, Some(loc));
            }
            g.automation = true;
        }
        // «A gift to the town»: `town` (all three stages done, the night at `minute`),
        // `town_work` (the bench done, the awning and… in progress: the night), `town_panel`
        // (the day: the bench done, the awning on offer, the panel open), `town_hint` (its
        // first day: the log line, the glowing row)
        "town" | "town_work" => {
            for id in ["bench", "awning", "book_box"] {
                let done = variant == "town" || id == "bench";
                if done || id == "awning" {
                    g.world.debug_restore(content, id, done, true);
                }
            }
            g.fast_forward(content, loc, night, Some(minute.unwrap_or(210)), true);
            let _ = g.world.drain_events();
        }
        "town_panel" => {
            g.world.debug_set_money(42_000);
            for id in ["photos", "brass", "windows", "jukebox", "bench"] {
                g.world.debug_restore(content, id, true, true);
            }
            let _ = g.world.drain_events();
            g.panel = Some(Panel::Restore);
        }
        "town_hint" => {
            g.world.debug_town_hint();
            g.automation = false;
            for e in g.world.drain_events() {
                g.handle_event(content, e, Some(loc));
            }
            g.automation = true;
        }
        "work" | "done" | "vignette" => {
            for id in &ids {
                g.world
                    .debug_restore(content, id, variant != "work", variant != "vignette");
            }
            g.fast_forward(content, loc, night, Some(minute.unwrap_or(210)), true);
            let _ = g.world.drain_events();
            if variant == "vignette" {
                g.automation = false;
                g.handle_event(
                    content,
                    SimEvent::RestoreVignette {
                        id: "photos".into(),
                        speaker: "mirek".into(),
                        agent: None,
                    },
                    Some(loc),
                );
                g.automation = true;
            }
        }
        _ => {
            g.world.debug_set_money(42_000);
            for id in ["photos", "brass"] {
                g.world.debug_restore(content, id, true, true);
            }
            let _ = g.command(
                content,
                sim::Command::Restore {
                    id: "windows".into(),
                },
            );
            let _ = g.world.drain_events();
            // `planner`: the day card with its Restore button, the panel closed
            if variant != "planner" {
                g.panel = Some(Panel::Restore);
            }
        }
    }
}
