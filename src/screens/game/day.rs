//! Day planning card (non-blocking, right side) and the warm, short morning summary.

use macroquad::prelude::*;

use super::world_view::{self as wv, sim};
use super::{Ctx, GameScreen};
use crate::i18n::{format_decimal, format_money, format_money_delta};
use crate::ui::draw::{fill_rrect, hline, with_a};
use crate::ui::{Align, Button, Glass, Icon, RectExt, TextStyle, Ui, draw_icon};
use sim::Mode;

/// The day's lone "Start the night" button shows on the bottom row (a big panel replaces
/// the day card).
fn start_only(g: &GameScreen) -> bool {
    g.hands.book.is_some()
        || matches!(
            g.panel,
            Some(
                super::Panel::App
                    | super::Panel::Duties
                    | super::Panel::Build
                    | super::Panel::Journal
                    | super::Panel::Payroll
                    | super::Panel::Attic
                    | super::Panel::Restore
            )
        )
}

fn start_button<'a>(loc: &crate::settings::Locale<'a>) -> Button<'a> {
    Button::new(loc.tr("ui.plan.start_night"))
        .primary()
        .icon(Icon::Moon)
        .shortcut("Enter")
}

/// The width of that lone button (with its glass) while it shows, for the dock to leave
/// room for it.
pub(super) fn start_button_width(g: &GameScreen, ui: &Ui, cx: &Ctx) -> Option<f32> {
    (g.world.phase() == sim::Phase::Day && g.summary.is_none() && start_only(g))
        .then(|| ui.button_width(&start_button(&cx.loc)) + 12.0 + 4.0)
}

/// By day the overview frames the café beside the planner card at the right
/// ([`super::scene::WorldScene::overview_camera_beside`]; at 1280 wide the card lay over the
/// café's right end), back to the whole screen at night — gliding there when the card comes
/// or goes. A view the player zoomed or moved stays theirs (the clamp still keeps it on the
/// stage, its x clear of the card).
pub fn camera(g: &mut GameScreen, dt: f32) {
    let want = if g.world.phase() == sim::Phase::Day && g.summary.is_none() {
        g.day_reserve
    } else {
        0.0
    };
    if (want - g.reserve).abs() < 0.5 {
        g.reserve = want;
        return;
    }
    let s = crate::camera::screen_px();
    let before = g.scene.overview_camera_beside(s, g.reserve);
    let k = if g.automation || crate::ui::motion::calm() {
        1.0
    } else {
        (dt * 5.0).min(1.0)
    };
    g.reserve += (want - g.reserve) * k;
    let at_overview = (g.cam.zoom / before.zoom - 1.0).abs() < 0.01
        && (g.cam.center.y - before.center.y).abs() * before.zoom < 2.0;
    if at_overview {
        let after = g.scene.overview_camera_beside(s, g.reserve);
        g.cam.zoom = after.zoom;
        g.cam.center.y = after.center.y;
    }
}

pub fn planning(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    if start_only(g) {
        // keep the screen clear for the big panels; the Start button lives in the dock row
        start_button_only(g, ui, cx);
        return;
    }
    let t = ui.theme.clone();
    let loc = cx.loc;
    let content = cx.content;
    let s = ui.screen();
    // a larger text size gets a little more width (the rows below grow in height with it)
    let w = 320.0 + 40.0 * ((t.text_scale - 1.0) / 0.3).clamp(0.0, 1.0);
    // the café keeps clear of the card (`camera`; the log beside it comes and goes)
    g.day_reserve = (12.0 + w + 10.0) * ui.scale();
    let x = if g.panel == Some(super::Panel::Log) {
        s.w - 12.0 - 360.0 - 12.0 - w
    } else {
        s.w - 12.0 - w
    };
    let night = g.world.night();
    let story = g.world.mode() == Mode::Story;
    // a special night adds its card under the story's night card: the planner grows by it,
    // up to the screen's height, so the trains, the crew and who may drop by still fit (never
    // a scroll; the Sandbox's planner has room, its town leaves that night free)
    let extra = if story && g.world.special_night(content).is_some() {
        special_card_h(ui) + 10.0
    } else {
        0.0
    };
    let h = if story {
        (s.h - 88.0 - 60.0).min(510.0 + extra)
    } else {
        // the Sandbox's planner fits its rows (its town card comes and goes with the
        // happenings, so a fixed height left an empty band above the buttons on most days):
        // set at once when it shows, eased when a row comes or goes during the day (stock
        // bought, the attic opening)
        let want = sandbox_planner_h(g, ui, cx, w);
        let id = ui.id("plan_sandbox_h");
        let a = ui.anim(id);
        if a.n == 0.0 {
            a.n = 1.0;
            a.v = want;
        }
        (s.h - 88.0 - 60.0).min(ui.ease_value(id, want, 0.08))
    };
    let pr = Rect::new(x, 88.0, w, h);
    g.anchors.push(("day.panel", pr));
    ui.glass(pr, &Glass::panel());
    let c = pr.inset(16.0);
    let mut y = c.y;
    // Row heights follow the text size (Settings → Accessibility): 20 pt at 100 %. The
    // lines below the money are dropped from the bottom up when the card runs out of room
    // (a large UI scale and text size on a 720p screen), never drawn over the buttons.
    let step = t.strong().line_h().max(t.small().line_h()).max(18.0) + 2.0;
    let small_h = t.small().line_h().max(16.0);
    // title
    let h1 = t.h1();
    ui.fonts.draw_in(
        &loc.trf("ui.plan.title", &[("day", &night.to_string())]),
        Rect::new(c.x, y, c.w, h1.line_h().max(20.0)),
        &h1,
        Align::Left,
    );
    y += h1.line_h().max(20.0) + 2.0;
    let wd = loc.tr_owned(&g.world.weekday().long_key());
    ui.fonts.draw_in(
        &loc.trf("ui.plan.next_night", &[("weekday", &wd)]),
        Rect::new(c.x, y, c.w, small_h),
        &t.small(),
        Align::Left,
    );
    y += small_h + 6.0;
    if story && let Some((title_key, hint_key)) = g.world.night_text_keys(content, night) {
        // (a fallback when the scene it announces isn't ready, `NightFallback`)
        let title = loc.tr_owned(&title_key);
        let hint = loc.tr_owned(&hint_key);
        let title_h = t.strong().line_h().max(20.0);
        let hint_h = 2.0 * t.small().line_h().max(16.0);
        let card_h = (title_h + hint_h + 18.0).max(76.0);
        let card = Rect::new(c.x, y, c.w, card_h);
        fill_rrect(card, 10.0, with_a(t.violet, 0.14));
        draw_icon(
            Icon::Moon,
            vec2(card.x + 16.0, card.y + 16.0),
            14.0,
            t.violet_400,
        );
        ui.fonts.draw_in(
            &format!(
                "{} · {}",
                loc.trf(
                    "ui.hud.night_of",
                    &[
                        ("night", &night.to_string()),
                        ("total", &content.story.nights_total.to_string())
                    ]
                ),
                title
            ),
            Rect::new(card.x + 30.0, card.y + 6.0, card.w - 36.0, title_h),
            &t.strong(),
            Align::Left,
        );
        ui.fonts.draw_wrapped(
            &hint,
            Rect::new(
                card.x + 12.0,
                card.y + 10.0 + title_h,
                card.w - 24.0,
                hint_h,
            ),
            &t.small().color(t.text),
            Align::Left,
            Some(2),
        );
        y += card_h + 10.0;
    }
    // a special night (Štědrý večer): its name and why it's quiet, both modes
    y = special_card(g, ui, cx, Rect::new(c.x, y, c.w, 0.0));
    // sandbox town life: tonight's happening / milestone, tomorrow on the town's calendar
    if !story {
        y = town_card(g, ui, cx, Rect::new(c.x, y, c.w, 0.0), night);
    }
    // where the free-flowing lines must stop: above the attic / restore row and the buttons
    let has_shop_row = g.world.attic(content).open
        || g.world.back_room(content).available
        || g.world
            .restorations(content)
            .cards
            .iter()
            .any(|c| !matches!(c.status, sim::RestoreStatus::Locked { .. }));
    let limit = c.bottom() - 72.0 - 4.0 - if has_shop_row { 32.0 } else { 0.0 };
    let fits = |y: f32, h: f32| y + h <= limit;
    // money
    // label left, value right: the label takes what the value leaves (never under it)
    let row = |ui: &mut Ui, y: f32, label: &str, value: &str, color: Color| {
        let vst = t.strong().color(color).tabular();
        let vw = ui.fonts.measure(value, &vst).min(c.w * 0.6);
        ui.fonts.draw_in(
            label,
            Rect::new(c.x, y, c.w - vw - 8.0, step - 2.0),
            &t.small(),
            Align::Left,
        );
        ui.fonts.draw_in(
            value,
            Rect::new(c.right() - vw, y, vw, step - 2.0),
            &vst,
            Align::Right,
        );
    };
    row(
        ui,
        y,
        loc.tr("ui.hud.money"),
        &format_money(loc.lang, g.world.money()),
        t.amber,
    );
    y += step;
    if g.world.debt() > 0 {
        row(
            ui,
            y,
            loc.tr("ui.summary.debt_left"),
            &format_money(loc.lang, g.world.debt()),
            t.text,
        );
        y += step;
    }
    if story
        && let Some(p) = content
            .story
            .payments
            .iter()
            .filter(|p| p.night >= night)
            .min_by_key(|p| p.night)
    {
        // Relaxed: the instalment will be covered (no money pressure)
        let key = if g.world.difficulty() == sim::Difficulty::Relaxed {
            "access.day.payment_covered"
        } else {
            "ui.hud.next_payment"
        };
        let txt = loc.trf(
            key,
            &[
                ("money", &format_money(loc.lang, p.amount)),
                ("night", &p.night.to_string()),
            ],
        );
        let color = if p.night == night {
            t.amber
        } else {
            t.text_dim
        };
        ui.fonts.draw_in(
            &txt,
            Rect::new(c.x, y, c.w, step - 2.0),
            &t.small_medium().color(color),
            Align::Left,
        );
        y += step;
    } else if !story {
        row(
            ui,
            y,
            loc.tr("ui.plan.rent"),
            &format_money(loc.lang, g.world.rent()),
            t.text,
        );
        y += step;
    }
    // sandbox «Challenge»: the season goal, nights left and strikes, the rivals
    if let Some(ch) = g.world.challenge(content) {
        let on_track = ch.earned >= ch.goal;
        row(
            ui,
            y,
            &loc.trf("challenge.plan.goal", &[("season", &ch.season.to_string())]),
            &format!(
                "{} / {}",
                crate::i18n::format_int(loc.lang, ch.earned),
                format_money(loc.lang, ch.goal)
            ),
            if on_track { t.emerald_400 } else { t.amber },
        );
        y += step;
        let mut txt = loc.trf(
            "challenge.plan.left",
            &[
                ("nights", &ch.nights_left.to_string()),
                ("strikes", &ch.strikes.to_string()),
                ("max", &ch.strikes_max.to_string()),
            ],
        );
        if !ch.rivals.is_empty() {
            txt.push_str(" · ");
            txt.push_str(&loc.trf(
                "challenge.plan.rivals",
                &[
                    ("n", &ch.rivals.len().to_string()),
                    ("percent", &format!("{:.0}", ch.loss * 100.0)),
                ],
            ));
        }
        ui.fonts.draw_fit(
            &txt,
            Rect::new(c.x, y, c.w, step - 2.0),
            &t.small()
                .color(if ch.strikes > 0 { t.amber } else { t.text_dim }),
            Align::Left,
            0.75,
        );
        y += step;
    }
    // the fridge: fresh stock / the room for it (sim::fridge)
    let fr = g.world.fridge(content);
    if fr.pieces > 0 && fits(y, step) {
        let label = if fr.worn() {
            "fridge.plan.worn"
        } else {
            "fridge.plan.label"
        };
        row(
            ui,
            y,
            loc.tr(label),
            &format!(
                "{} / {}",
                crate::i18n::format_int(loc.lang, fr.fresh),
                format_money(loc.lang, fr.capacity)
            ),
            if fr.over() || fr.worn() {
                t.amber
            } else {
                t.text
            },
        );
        y += step;
    }
    // tonight: the trains and who's on shift (rows like the money: label left, value right)
    // (in the night's order from the 21:00 preparation: a special night's extra train is
    // listed last in trains.ron)
    let mut runs: Vec<_> = content
        .trains
        .trains
        .iter()
        .filter(|tr| tr.announce_if.is_empty() && g.world.train_runs(content, &tr.id))
        .collect();
    runs.sort_by_key(|tr| (tr.arrives.minute_of_day + 1440 - 21 * 60) % 1440);
    let times: Vec<String> = runs.iter().map(|tr| tr.arrives.to_string()).collect();
    if fits(y, step) {
        // up to five times: the label keeps its word, the times take the rest (small type,
        // shrinking a little before they'd be cut)
        let label = loc.tr("ui.plan.forecast_trains");
        let lw = ui.fonts.measure(label, &t.small()) + 12.0;
        ui.fonts.draw_in(
            label,
            Rect::new(c.x, y, lw, step - 2.0),
            &t.small(),
            Align::Left,
        );
        ui.fonts.draw_fit(
            &times.join(", "),
            Rect::new(c.x + lw, y, c.w - lw, step - 2.0),
            &t.small_medium().color(t.text).tabular(),
            Align::Right,
            0.8,
        );
        y += step;
    }
    let on = g
        .world
        .staff()
        .iter()
        .filter(|s| {
            g.world
                .app()
                .published
                .get(&s.id)
                .is_some_and(|w| w[g.world.weekday() as usize] != sim::Shift::Off)
                || s.owner
        })
        .count();
    if fits(y, step) {
        row(
            ui,
            y,
            loc.tr("ui.plan.crew_tonight"),
            &on.to_string(),
            t.text,
        );
        y += step;
    }
    hline(c.x, c.right(), y + 4.0, t.divider);
    y += 12.0;
    // yesterday
    let micro_h = t.micro().line_h().max(14.0) + 4.0;
    if let Some(sm) = g.world.last_summary().cloned()
        && fits(y, micro_h + step + 4.0)
    {
        ui.fonts.draw_in(
            loc.tr("ui.plan.yesterday"),
            Rect::new(c.x, y, c.w, micro_h),
            &t.micro(),
            Align::Left,
        );
        y += micro_h;
        let txt = loc.trf(
            "ui.plan.yesterday_line",
            &[
                ("served", &sm.guests_served.to_string()),
                ("money", &format_money_delta(loc.lang, sm.net)),
            ],
        );
        ui.fonts.draw_in(
            &txt,
            Rect::new(c.x, y, c.w, step - 2.0),
            &t.small().color(t.text),
            Align::Left,
        );
        y += step + 4.0;
    }
    // grandma's attic (and the back room) and «Lida's café, restored»: one row of two compact
    // buttons above the shortcuts, once either is there
    let attic = g.world.attic(content);
    let attic_label = (attic.open || g.world.back_room(content).available).then(|| {
        let fresh = attic.offers.iter().filter(|o| !o.owned).count();
        // (the short name: half a row at 1280×720 in every language; the full one in the
        // tooltip)
        if fresh > 0 {
            format!("{} · {fresh}", loc.tr("ui.restore.attic_short"))
        } else {
            loc.tr_owned("ui.restore.attic_short")
        }
    });
    let restore = g.world.restorations(content);
    let restore_label = restore
        .cards
        .iter()
        .any(|c| !matches!(c.status, sim::RestoreStatus::Locked { .. }))
        .then(|| {
            if restore.available > 0 {
                format!("{} · {}", loc.tr("ui.restore.button"), restore.available)
            } else {
                loc.tr_owned("ui.restore.button")
            }
        });
    let shop_h = if attic_label.is_some() || restore_label.is_some() {
        32.0
    } else {
        0.0
    };
    // regulars expected (story knows the schedule)
    if story {
        let regs: Vec<String> = content
            .regulars
            .iter()
            .filter(|r| r.visits_story_night(night) && !r.is_cameo())
            .map(|r| loc.tr_owned(&r.name_key()))
            .collect();
        // what still has to fit below them: the header (the buttons are under `limit`)
        let room = limit - y;
        let rows_max = if room >= micro_h + 26.0 + 30.0 {
            2
        } else if room >= micro_h + 30.0 {
            1
        } else {
            0
        };
        if !regs.is_empty() && rows_max > 0 {
            ui.fonts.draw_in(
                loc.tr("ui.plan.regulars"),
                Rect::new(c.x, y, c.w, micro_h),
                &t.micro(),
                Align::Left,
            );
            y += micro_h;
            // at most two rows of chips (one on a short card); the rest fold into "+n" (the
            // card has a fixed height)
            let mut x = c.x;
            let mut row = 0;
            let total = regs.len();
            for (i, n) in regs.iter().enumerate() {
                let cw = ui.chip_width(n, true);
                let more_w = ui.chip_width("+9", false) + 6.0;
                let last_row = row + 1 == rows_max;
                let fits = x + cw <= c.right()
                    && (!last_row || i + 1 == total || x + cw + more_w <= c.right());
                if !fits {
                    if last_row {
                        let rest = format!("+{}", total - i);
                        ui.chip(vec2(x, y), &rest, crate::ui::Tone::Neutral, None);
                        break;
                    }
                    x = c.x;
                    y += 26.0;
                    row += 1;
                }
                let r = ui.chip(vec2(x, y), n, crate::ui::Tone::Accent, Some(Icon::Heart));
                x = r.right() + 6.0;
            }
            y += 30.0;
        } else if !regs.is_empty() && room >= 0.0 && fits(y, step) {
            // a short card: one line of names
            draw_icon(
                Icon::Heart,
                vec2(c.x + 6.0, y + (step - 2.0) / 2.0),
                12.0,
                t.violet_400,
            );
            ui.fonts.draw_fit(
                &regs.join(", "),
                Rect::new(c.x + 18.0, y, c.w - 18.0, step - 2.0),
                &t.small().color(t.text),
                Align::Left,
                0.8,
            );
            y += step + 2.0;
        }
    }
    if shop_h > 0.0 {
        // the attic on the left, the restorations on the right (a lone one keeps its half),
        // right above the shortcuts
        let row = Rect::new(c.x, c.bottom() - 72.0 - 6.0 - 26.0, c.w, 26.0);
        let (left, right) = row.split_left(row.w / 2.0 - 3.0, 6.0);
        if let Some(l) = attic_label.as_deref() {
            let b = Button::new(l)
                .ghost()
                .icon(Icon::Home)
                .tooltip(loc.tr("ui.attic.title"));
            if ui.button("plan_attic", left, &b).clicked {
                super::attic_ui::toggle(g);
            }
        }
        if let Some(l) = restore_label.as_deref() {
            // the first day a project can start: a soft breathing glow until it's opened
            if super::restore_ui::row_glows(g) {
                let k = crate::ui::motion::pulse(g.time * 2.2);
                fill_rrect(right.grow(3.0), 10.0, with_a(t.amber, 0.10 + 0.12 * k));
                crate::ui::draw::stroke_rrect(
                    right.grow(1.0),
                    8.0,
                    1.5,
                    with_a(t.amber, 0.35 + 0.35 * k),
                );
            }
            let b = Button::new(l)
                .ghost()
                .icon(Icon::Sparkle)
                .tooltip(loc.tr("ui.restore.title"));
            if ui.button("plan_restore", right, &b).clicked {
                super::restore_ui::toggle(g);
            }
        }
    }
    let _ = y;
    // shortcuts to the panels
    let br = Rect::new(c.x, c.bottom() - 72.0, c.w, 28.0);
    // (story: building arrives on the second day — then the row splits in two)
    let build = super::hud::Reveal::Build.shown(g);
    let (a, b) = if build {
        br.split_left(br.w / 2.0 - 3.0, 6.0)
    } else {
        (br, Rect::default())
    };
    if ui
        .button(
            "plan_app",
            a,
            &Button::new(loc.tr("ui.toolbar.app"))
                .icon(Icon::Calendar)
                .shortcut(&crate::settings::keys::label(
                    crate::settings::keys::Action::App,
                )),
        )
        .clicked
    {
        g.panel = Some(super::Panel::App);
    }
    if build
        && ui
            .button(
                "plan_build",
                b,
                &Button::new(loc.tr("ui.toolbar.build"))
                    .icon(Icon::Build)
                    .shortcut(&crate::settings::keys::label(
                        crate::settings::keys::Action::Build,
                    )),
            )
            .clicked
    {
        g.panel = Some(super::Panel::Build);
    }
    let sr = Rect::new(c.x, c.bottom() - 36.0, c.w, 36.0);
    g.anchors.push(("day.start", sr));
    if ui
        .button(
            "start_night",
            sr,
            &Button::new(loc.tr("ui.plan.start_night"))
                .primary()
                .icon(Icon::Moon)
                .shortcut("Enter"),
        )
        .clicked
    {
        g.start_night(content);
    }
}

/// The planner's town-life card (sandbox): tonight's happening (what it is, what the town
/// would love), a milestone night, and tomorrow's happening announced a day ahead. Returns
/// the y below it (`r.y` when there's nothing to show).
/// Tonight's special night (`seasons.ron` → `nights`), compact: "Tonight · Štědrý večer" and
/// one short line of what's different (`special_night.<id>.plan`); the whole sentence is its
/// tooltip. Returns the y below it.
fn special_card(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx, r: Rect) -> f32 {
    let Some(n) = g.world.special_night(cx.content) else {
        return r.y;
    };
    let t = ui.theme.clone();
    let loc = cx.loc;
    let title_h = t.strong().line_h().max(20.0);
    let line_h = t.small().line_h().max(16.0);
    let card = Rect::new(r.x, r.y, r.w, special_card_h(ui));
    g.anchors.push(("day.special_night", card));
    fill_rrect(card, 10.0, with_a(t.amber, 0.12));
    draw_icon(
        Icon::Star,
        vec2(card.x + 16.0, card.y + 6.0 + title_h / 2.0),
        14.0,
        t.amber,
    );
    ui.fonts.draw_fit(
        &loc.trf("town.plan.tonight", &[("name", loc.tr(&n.name_key()))]),
        Rect::new(card.x + 30.0, card.y + 6.0, card.w - 36.0, title_h),
        &t.strong(),
        Align::Left,
        0.8,
    );
    ui.fonts.draw_fit(
        loc.tr(&n.plan_key()),
        Rect::new(card.x + 30.0, card.y + 6.0 + title_h, card.w - 36.0, line_h),
        &t.small().color(t.text),
        Align::Left,
        0.8,
    );
    let resp = ui.interact(ui.id("special_night_card"), card);
    ui.tooltip(&resp, loc.tr(&n.toast_key()));
    card.bottom() + 10.0
}

/// The special night card's height: its title and one short line.
fn special_card_h(ui: &Ui) -> f32 {
    let t = &ui.theme;
    t.strong().line_h().max(20.0) + t.small().line_h().max(16.0) + 14.0
}

/// The Sandbox planner's height for its rows, as [`planning`] lays them out (keep the two in
/// step): the title, the special night and town cards, the money / rent / challenge / fridge /
/// trains / crew rows, last night, then the attic row and the buttons.
fn sandbox_planner_h(g: &GameScreen, ui: &Ui, cx: &Ctx, w: f32) -> f32 {
    let t = &ui.theme;
    let content = cx.content;
    let night = g.world.night();
    let cw = w - 32.0;
    let step = t.strong().line_h().max(t.small().line_h()).max(18.0) + 2.0;
    let small_h = t.small().line_h().max(16.0);
    let micro_h = t.micro().line_h().max(14.0) + 4.0;
    // title and "the night of …"
    let mut h = t.h1().line_h().max(20.0) + 2.0 + small_h + 6.0;
    if g.world.special_night(content).is_some() {
        h += special_card_h(ui) + 10.0;
    }
    h += town_card_h(g, ui, cx, cw, night);
    // money, rent, the debt, the challenge's two rows, the fridge, the trains, the crew
    let mut rows = 2 + 2;
    if g.world.debt() > 0 {
        rows += 1;
    }
    if g.world.challenge(content).is_some() {
        rows += 2;
    }
    if g.world.fridge(content).pieces > 0 {
        rows += 1;
    }
    h += rows as f32 * step + 12.0;
    if g.world.last_summary().is_some() {
        h += micro_h + step + 4.0;
    }
    // the gap above the attic / restore row and the buttons (`limit`), and a little air
    let shop_row = g.world.attic(content).open
        || g.world.back_room(content).available
        || g.world
            .restorations(content)
            .cards
            .iter()
            .any(|c| !matches!(c.status, sim::RestoreStatus::Locked { .. }));
    h += 4.0 + 6.0 + if shop_row { 32.0 } else { 0.0 } + 72.0;
    (h + 32.0).ceil()
}

/// [`town_card`]'s height (it draws nothing).
fn town_card_h(g: &GameScreen, ui: &Ui, cx: &Ctx, w: f32, night: u32) -> f32 {
    let t = &ui.theme;
    let loc = cx.loc;
    let hint_st = t.small().color(t.text);
    let hint_h = |hint: &str| ui.fonts.wrapped_height(hint, w - 24.0, &hint_st, Some(3));
    let mut h = 0.0;
    if let Some(hap) = g.world.happening_on(night) {
        h += 54.0 + hint_h(loc.tr(&hap.hint_key())) + 8.0;
    }
    if g.world.is_milestone_night(night) {
        let hint = loc.trf(
            "town.plan.milestone_hint",
            &[("n", &night.to_string()), ("cafe", g.world.cafe_name())],
        );
        h += 34.0 + hint_h(&hint) + 8.0;
    }
    if g.world.happening_on(night + 1).is_some() {
        h += 22.0;
    }
    h
}

fn town_card(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx, r: Rect, night: u32) -> f32 {
    let t = ui.theme.clone();
    let loc = cx.loc;
    let mut y = r.y;
    let hap = g.world.happening_on(night);
    let milestone = g.world.is_milestone_night(night);
    // (the cards grow with their hint: a Russian one or a large text size never gets cut)
    let hint_st = t.small().color(t.text);
    if let Some(h) = hap {
        let hint = loc.tr_owned(&h.hint_key());
        let hh = ui
            .fonts
            .wrapped_height(&hint, r.w - 24.0, &hint_st, Some(3));
        let card = Rect::new(r.x, y, r.w, 54.0 + hh);
        g.anchors.push(("day.happening", card));
        fill_rrect(card, 10.0, with_a(t.amber, 0.12));
        draw_icon(
            Icon::Calendar,
            vec2(card.x + 16.0, card.y + 16.0),
            14.0,
            t.amber,
        );
        ui.fonts.draw_fit(
            &loc.trf("town.plan.tonight", &[("name", loc.tr(&h.name_key()))]),
            Rect::new(card.x + 30.0, card.y + 6.0, card.w - 36.0, 20.0),
            &t.strong(),
            Align::Left,
            0.8,
        );
        ui.fonts.draw_wrapped(
            &hint,
            Rect::new(card.x + 12.0, card.y + 28.0, card.w - 24.0, hh),
            &hint_st,
            Align::Left,
            Some(3),
        );
        let gy = card.y + 32.0 + hh;
        draw_icon(Icon::Star, vec2(card.x + 18.0, gy + 8.0), 10.0, t.amber);
        ui.fonts.draw_fit(
            &loc.trf(
                "town.goal.target",
                &[
                    ("goal", loc.tr(&h.goal_key())),
                    ("n", &h.goal.count().to_string()),
                ],
            ),
            Rect::new(card.x + 28.0, gy, card.w - 36.0, 16.0),
            &t.small_medium().color(t.amber),
            Align::Left,
            0.8,
        );
        y += card.h + 8.0;
    }
    if milestone {
        let n = night.to_string();
        let hint = loc.trf(
            "town.plan.milestone_hint",
            &[("n", &n), ("cafe", g.world.cafe_name())],
        );
        let hh = ui
            .fonts
            .wrapped_height(&hint, r.w - 24.0, &hint_st, Some(3));
        let card = Rect::new(r.x, y, r.w, 34.0 + hh);
        g.anchors.push(("day.milestone", card));
        fill_rrect(card, 10.0, with_a(t.violet, 0.14));
        draw_icon(
            Icon::Sparkle,
            vec2(card.x + 16.0, card.y + 16.0),
            14.0,
            t.violet_400,
        );
        ui.fonts.draw_fit(
            &loc.trf("town.plan.milestone", &[("n", &n)]),
            Rect::new(card.x + 30.0, card.y + 6.0, card.w - 36.0, 20.0),
            &t.strong(),
            Align::Left,
            0.8,
        );
        ui.fonts.draw_wrapped(
            &hint,
            Rect::new(card.x + 12.0, card.y + 28.0, card.w - 24.0, hh),
            &hint_st,
            Align::Left,
            Some(3),
        );
        y += card.h + 8.0;
    }
    if let Some(h) = g.world.happening_on(night + 1) {
        draw_icon(Icon::Calendar, vec2(r.x + 7.0, y + 8.0), 11.0, t.indigo_300);
        ui.fonts.draw_fit(
            &loc.trf("town.tomorrow", &[("name", loc.tr(&h.name_key()))]),
            Rect::new(r.x + 18.0, y, r.w - 18.0, 16.0),
            &t.small_medium().color(t.indigo_300),
            Align::Left,
            0.8,
        );
        y += 22.0;
    }
    y
}

fn start_button_only(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    let loc = cx.loc;
    let s = ui.screen();
    let b = start_button(&loc);
    let w = ui.button_width(&b) + 12.0;
    let r = Rect::new(s.w - 12.0 - w, s.h - 12.0 - 36.0, w, 36.0);
    g.anchors.push(("day.start", r));
    ui.glass(r.inset(-4.0), &Glass::hud());
    if ui.button("start_night_small", r, &b).clicked {
        g.start_night(cx.content);
    }
}

pub fn summary(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    let Some(sm) = g.summary.clone() else { return };
    let t = ui.theme.clone();
    let loc = cx.loc;
    let s = ui.screen();
    // dim the world a little
    let dim = ui.ease_value(ui.id("summary_dim"), 1.0, 0.25);
    draw_rectangle(0.0, 0.0, s.w, s.h, Color::new(0.03, 0.02, 0.08, 0.45 * dim));
    // the night's polaroid develops beside the numbers (pick one of the three)
    let photo = g.world.pending_polaroids().is_some();
    let pw = if photo { 300.0 } else { 0.0 };
    // "What the café gave you tonight": a heading + one row per line (the purchases' lines,
    // then the rituals done by hand)
    let gave = sm.payoff.len() + sm.rituals.len();
    // a line too long for one row (Russian, a large text size) wraps onto a second one
    // instead of being cut
    let gave_h: f32 = sm
        .payoff
        .iter()
        .chain(&sm.rituals)
        .map(|l| payoff_row_h(ui, &payoff_text(&loc, l)))
        .sum();
    let pay_h = if gave == 0 { 0.0 } else { 24.0 + gave_h }
        + if sm.challenge.is_empty() {
            0.0
        } else {
            24.0 + 18.0 * sm.challenge.len() as f32
        }
        + if sm.town.is_empty() {
            0.0
        } else {
            24.0 + 18.0 * sm.town.len() as f32
        };
    // the money block: supplies and rent always, the rest only when they happened
    let money_h = 22.0
        * [sm.other_income, sm.purchases, sm.other_expenses]
            .iter()
            .filter(|v| **v != 0)
            .count() as f32
        + 22.0;
    // "Behind the counter": what Karolina made with her own hands tonight (feel pass: the
    // morning used to be all accounting; the player's own work comes first now)
    let hands = hands_stats(&sm);
    let hands_h = if hands.is_empty() {
        0.0
    } else {
        HANDS_H + 10.0
    };
    // the panel always kept ~90 pt of air above its button: the strip takes most of it, so
    // the panel grows by 18 pt only and stays clear of the HUD at 720p
    let grow = if hands.is_empty() {
        0.0
    } else {
        hands_h - 40.0
    };
    let (w, h) = (440.0 + pw, (430.0 + money_h + pay_h + grow).min(s.h - 24.0));
    // a little below the middle: at 720p the top HUD (clock, money) is taller than the dock
    let pr = Rect::new((s.w - w) / 2.0, ((s.h - h) / 2.0 + 8.0).max(12.0), w, h);
    ui.glass(pr, &Glass::panel().radius(14.0));
    let c = Rect::new(pr.x, pr.y, 440.0, pr.h).inset(22.0);
    if photo {
        let area = Rect::new(pr.x + 440.0 - 6.0, pr.y + 16.0, pw - 16.0, pr.h - 32.0);
        crate::ui::draw::vline(area.x - 6.0, pr.y + 22.0, pr.bottom() - 22.0, t.divider);
        super::journal_ui::morning_pick(g, ui, cx, area);
    }
    draw_icon(Icon::Sun, vec2(c.x + 10.0, c.y + 12.0), 20.0, t.amber);
    ui.fonts.draw(
        &loc.trf("ui.summary.title", &[("night", &sm.night.to_string())]),
        c.x + 28.0,
        c.y + 19.0,
        &t.title(),
    );
    // the numbers between the title and the button; when they don't fit (a short window, a
    // large UI scale, a long night's list) they scroll instead of running under the button.
    // Their height is the one measured last frame.
    let body = Rect::new(
        pr.x + 2.0,
        c.y + 40.0,
        440.0 - 4.0,
        c.bottom() - 34.0 - 8.0 - (c.y + 40.0),
    );
    let body_h_id = ui.id("summary_body_h");
    let body_h = ui.anim(body_h_id).n;
    let sa = (body_h > body.h + 0.5).then(|| ui.begin_scroll("summary_body", body, body_h));
    let y0 = sa.as_ref().map_or(body.y, |sa| sa.top());
    let mut y = y0;
    if !hands.is_empty() {
        hands_strip(ui, &loc, Rect::new(c.x, y, c.w, HANDS_H), sm.night, &hands);
        y += hands_h;
    }
    let line = |ui: &mut Ui, y: f32, label: &str, value: String, color: Color| {
        ui.fonts.draw_in(
            label,
            Rect::new(c.x, y, c.w * 0.6, 18.0),
            &t.body(),
            Align::Left,
        );
        ui.fonts.draw_in(
            &value,
            Rect::new(c.x + c.w * 0.4, y, c.w * 0.6, 18.0),
            &t.strong().color(color).tabular(),
            Align::Right,
        );
    };
    line(
        ui,
        y,
        loc.tr("ui.summary.served"),
        sm.guests_served.to_string(),
        t.text,
    );
    y += 22.0;
    if sm.guests_left_unhappy > 0 {
        line(
            ui,
            y,
            loc.tr("ui.summary.left_unhappy"),
            sm.guests_left_unhappy.to_string(),
            t.text_dim,
        );
        y += 22.0;
    }
    hline(c.x, c.right(), y + 4.0, t.divider);
    y += 12.0;
    line(
        ui,
        y,
        loc.tr("ui.summary.revenue"),
        format_money(loc.lang, sm.revenue),
        t.emerald_400,
    );
    y += 22.0;
    line(
        ui,
        y,
        loc.tr("ui.summary.tips"),
        format_money(loc.lang, sm.tips),
        t.emerald_400,
    );
    y += 22.0;
    line(
        ui,
        y,
        loc.tr("ui.summary.wages"),
        format_money(loc.lang, -sm.wages),
        t.text,
    );
    y += 22.0;
    if sm.other_income != 0 {
        line(
            ui,
            y,
            loc.tr("ui.summary.other_income"),
            format_money(loc.lang, sm.other_income),
            t.emerald_400,
        );
        y += 22.0;
    }
    // one line per kind of cost (0.2.5: furniture bought at night used to hide in one
    // «supplies & running costs» line and looked like the café's daily costs)
    let costs = [
        ("ui.summary.supplies", sm.supplies, true),
        ("ui.summary.rent", sm.rent, true),
        ("ui.summary.purchases", sm.purchases, false),
        ("ui.summary.other_costs", sm.other_expenses, false),
    ];
    for (key, amount, always) in costs {
        if always || amount != 0 {
            line(ui, y, loc.tr(key), format_money(loc.lang, -amount), t.text);
            y += 22.0;
        }
    }
    if sm.payment != 0 || sm.payment_missed {
        let label = if sm.payment_missed {
            loc.tr("ui.summary.payment_missed")
        } else {
            loc.tr("ui.summary.payment")
        };
        line(
            ui,
            y,
            label,
            format_money(loc.lang, -sm.payment.abs()),
            if sm.payment_missed { t.red_400 } else { t.text },
        );
        y += 22.0;
    }
    hline(c.x, c.right(), y + 4.0, t.divider);
    y += 12.0;
    line(
        ui,
        y,
        loc.tr("ui.summary.profit"),
        format_money_delta(loc.lang, sm.net),
        if sm.net >= 0 { t.amber } else { t.red_400 },
    );
    y += 26.0;
    let delta = (sm.reputation_end - sm.reputation_start) / 20.0;
    let rep = loc.trf(
        "ui.summary.reputation",
        &[
            (
                "value",
                &format_decimal(loc.lang, sm.reputation_end / 20.0, 1),
            ),
            (
                "delta",
                &format!(
                    "{}{}",
                    if delta >= 0.0 { "+" } else { "−" },
                    format_decimal(loc.lang, delta.abs(), 1)
                ),
            ),
        ],
    );
    draw_icon(Icon::Star, vec2(c.x + 8.0, y + 9.0), 14.0, t.amber);
    ui.fonts.draw_in(
        &rep,
        Rect::new(c.x + 20.0, y, c.w - 20.0, 18.0),
        &t.body(),
        Align::Left,
    );
    y += 24.0;
    if g.world.mode() == Mode::Story {
        let notes = g.world.notes_found().len();
        draw_icon(Icon::Note, vec2(c.x + 8.0, y + 9.0), 14.0, t.violet_400);
        let mut txt = loc.trf("ui.summary.notes_found", &[("n", &notes.to_string())]);
        if !sm.notes_found.is_empty() {
            txt.push_str(&format!(" · {}", loc.tr("ui.summary.new_note")));
        }
        ui.fonts.draw_in(
            &txt,
            Rect::new(c.x + 20.0, y, c.w - 20.0, 18.0),
            &t.body(),
            Align::Left,
        );
        y += 24.0;
    }
    if gave > 0 {
        hline(c.x, c.right(), y + 2.0, t.divider);
        y += 8.0;
        ui.fonts.draw(
            &loc.tr("purchases.summary.title").to_uppercase(),
            c.x,
            y + 12.0,
            &t.micro(),
        );
        y += 18.0;
        for l in &sm.payoff {
            // the fridge's lines carry a snowflake; what went off is dimmed
            let (icon, color) = if l.key.starts_with("purchases.line.spoiled") {
                (Icon::Snowflake, t.text_dim)
            } else if l.key.starts_with("purchases.line.fridge") {
                (Icon::Snowflake, t.amber)
            } else {
                (Icon::Sparkle, t.amber)
            };
            draw_icon(icon, vec2(c.x + 7.0, y + 8.0), 11.0, color);
            y += payoff_row(ui, &payoff_text(&loc, l), c.x + 18.0, y);
        }
        // the rituals by hand: a hand, grandma's habits a feather
        for l in &sm.rituals {
            let (icon, color) = if l.key.ends_with(".habit") {
                (Icon::Feather, t.violet_400)
            } else {
                (Icon::Hand, t.amber)
            };
            draw_icon(icon, vec2(c.x + 7.0, y + 8.0), 11.0, color);
            y += payoff_row(ui, &payoff_text(&loc, l), c.x + 18.0, y);
        }
    }
    // sandbox «Challenge»: the season goal, the rivals' toll, a strike
    if !sm.challenge.is_empty() {
        hline(c.x, c.right(), y + 2.0, t.divider);
        y += 8.0;
        // (the night's own season: after its last night the next one has already begun)
        let season = (sm.night.max(1) - 1) / cx.content.sandbox.challenge.season_nights.max(1) + 1;
        ui.fonts.draw(
            &loc.trf(
                "challenge.summary.title",
                &[("season", &season.to_string())],
            )
            .to_uppercase(),
            c.x,
            y + 12.0,
            &t.micro(),
        );
        y += 18.0;
        for l in &sm.challenge {
            let (icon, color) = if l.key.ends_with("missed") || l.key.ends_with("debt") {
                (Icon::Warning, t.red_400)
            } else if l.key.ends_with("goal_met") {
                (Icon::Star, t.emerald_400)
            } else if l.key.contains("rival") {
                (Icon::Door, t.amber)
            } else if l.key.ends_with("strengths") {
                (Icon::Heart, t.violet_400)
            } else {
                (Icon::Calendar, t.indigo_300)
            };
            draw_icon(icon, vec2(c.x + 7.0, y + 8.0), 11.0, color);
            ui.fonts.draw_fit(
                &wv::tr_args(&loc, &l.key, &l.args),
                Rect::new(c.x + 18.0, y, c.w - 18.0, 16.0),
                &t.small().color(t.text),
                Align::Left,
                0.8,
            );
            y += 18.0;
        }
    }
    // sandbox town life: the happening, a milestone, the town's regulars, tomorrow
    if !sm.town.is_empty() {
        hline(c.x, c.right(), y + 2.0, t.divider);
        y += 8.0;
        ui.fonts.draw(
            &loc.tr("town.summary.title").to_uppercase(),
            c.x,
            y + 12.0,
            &t.micro(),
        );
        y += 18.0;
        for l in &sm.town {
            let (icon, color) = if l.key.ends_with(".met") {
                (Icon::Star, t.emerald_400)
            } else if l.key.ends_with(".missed") {
                (Icon::Calendar, t.text_dim)
            } else if l.key.ends_with(".milestone") {
                (Icon::Sparkle, t.amber)
            } else if l.key.contains(".regular.") {
                (Icon::Heart, t.violet_400)
            } else {
                (Icon::Calendar, t.indigo_300)
            };
            draw_icon(icon, vec2(c.x + 7.0, y + 8.0), 11.0, color);
            ui.fonts.draw_fit(
                &wv::tr_args(&loc, &l.key, &super::journal_ui::sys_args(&loc, &l.args)),
                Rect::new(c.x + 18.0, y, c.w - 18.0, 16.0),
                &t.small().color(t.text),
                Align::Left,
                0.8,
            );
            y += 18.0;
        }
    }
    // a warm closing line (about her own night when it stood out)
    let mood = closing_line(&sm);
    let mood_st = t.small().color(t.indigo_300);
    let mood_h = ui
        .fonts
        .wrapped_height(loc.tr(mood), c.w, &mood_st, Some(2));
    ui.fonts.draw_wrapped(
        loc.tr(mood),
        Rect::new(c.x, y + 4.0, c.w, 40.0),
        &mood_st,
        Align::Left,
        Some(2),
    );
    ui.anim(body_h_id).n = y + 4.0 + mood_h - y0;
    if let Some(sa) = sa {
        ui.end_scroll(sa);
    }
    let b = Button::new(loc.tr("ui.summary.continue"))
        .primary()
        .icon(Icon::Sun)
        .shortcut("Enter");
    let bw = ui.button_width(&b).max(160.0);
    if ui
        .button(
            "summary_ok",
            Rect::new(c.right() - bw, c.bottom() - 34.0, bw, 34.0),
            &b,
        )
        .clicked
    {
        super::journal_ui::keep_morning(g, cx.content);
        g.summary = None;
        super::walk_home::begin(g, cx.content, None);
    }
    let _ = wv::clock_of_minute(0);
}

/// Height of the morning's "behind the counter" strip.
const HANDS_H: f32 = 48.0;

/// The morning's hand-made numbers: (value, label key), two or three of them — the cups
/// Karolina made, how many by hand, and the wishes she got just right (or, on a night
/// without wishes, the regulars' cups). Empty when she stepped back all night.
fn hands_stats(sm: &sim::NightSummary) -> Vec<(String, &'static str)> {
    if sm.karolina_items == 0 {
        return Vec::new();
    }
    let mut v = vec![
        (sm.karolina_items.to_string(), "ui.summary.hands.cups"),
        (sm.minigames.to_string(), "ui.summary.hands.by_hand"),
    ];
    if sm.wishes_served > 0 {
        v.push((
            format!("{} / {}", sm.wishes_perfect, sm.wishes_served),
            "ui.summary.hands.just_right",
        ));
    } else if sm.regular_items_karolina > 0 {
        v.push((
            sm.regular_items_karolina.to_string(),
            "ui.summary.hands.regulars",
        ));
    }
    v
}

/// The strip itself: a warm well with the numbers counting up (still under calm motion).
fn hands_strip(
    ui: &mut Ui,
    loc: &crate::settings::Locale,
    r: Rect,
    night: u32,
    stats: &[(String, &'static str)],
) {
    let t = ui.theme.clone();
    fill_rrect(r, 10.0, with_a(t.amber, 0.08));
    let k = if crate::ui::motion::calm() {
        1.0
    } else {
        ui.ease_value(ui.id(("summary_hands", night)), 1.0, 0.35)
    };
    let cw = r.w / stats.len() as f32;
    let num = t.h1().color(t.amber).tabular();
    for (i, (value, key)) in stats.iter().enumerate() {
        let cell = Rect::new(r.x + cw * i as f32, r.y, cw, r.h).inset(6.0);
        // "3 / 5" counts up its first number only
        let shown = count_up(value, k);
        ui.fonts.draw_in(
            &shown,
            Rect::new(cell.x, cell.y + 1.0, cell.w, 20.0),
            &num,
            Align::Center,
        );
        let label = loc.tr(key);
        let st = ui
            .fonts
            .fit_width(label, cell.w, &t.small().color(t.text_dim));
        ui.fonts.draw_in(
            label,
            Rect::new(cell.x, cell.y + 21.0, cell.w, 16.0),
            &st,
            Align::Center,
        );
    }
}

/// `value`'s leading number at `k` (0..1) of the way up; the rest as it is.
fn count_up(value: &str, k: f32) -> String {
    let digits = value.chars().take_while(char::is_ascii_digit).count();
    match value[..digits].parse::<u32>() {
        Ok(n) if k < 0.999 => format!(
            "{}{}",
            (n as f32 * k.clamp(0.0, 1.0)).round() as u32,
            &value[digits..]
        ),
        _ => value.to_string(),
    }
}

/// The morning's last line: a rough night first, then her own night when it stood out
/// (most wishes just right, a long rhythm), then the café's mood.
fn closing_line(sm: &sim::NightSummary) -> &'static str {
    let hard = sm.guests_served > 0 && sm.avg_satisfaction < 45.0;
    if hard {
        "ui.summary.mood_hard"
    } else if sm.wishes_perfect >= 3 && sm.wishes_perfect * 2 >= sm.wishes_served {
        "ui.summary.mood_just_right"
    } else if sm.best_rhythm >= 4 {
        "ui.summary.mood_rhythm"
    } else if sm.avg_satisfaction >= 70.0 {
        "ui.summary.mood_good"
    } else {
        "ui.summary.mood_ok"
    }
}

/// One "What the café gave you tonight" line in words: `@key` args are translated (piece and
/// level names), `money` is formatted.
/// Width of a summary payoff row's text (the summary column minus its icon).
const PAYOFF_W: f32 = 440.0 - 44.0 - 18.0;

/// The style of a summary payoff row (a tighter line box for the wrapped ones).
fn payoff_style(ui: &Ui) -> TextStyle {
    ui.theme.small().color(ui.theme.text).line_height(1.3)
}

/// Height of a summary payoff row: one line (up to 10 % smaller if needed), or two at the
/// full size when even that doesn't fit (a line never ends up smaller than its neighbours).
fn payoff_row_h(ui: &Ui, text: &str) -> f32 {
    let st = payoff_style(ui);
    if ui.fonts.measure(text, &st.size(st.size * 0.9)) <= PAYOFF_W {
        18.0
    } else {
        st.line_h() * 2.0 + 4.0
    }
}

/// Draws a summary payoff row at `(x, y)`; returns its height.
fn payoff_row(ui: &mut Ui, text: &str, x: f32, y: f32) -> f32 {
    let st = payoff_style(ui);
    let h = payoff_row_h(ui, text);
    if h <= 18.0 {
        let st = ui.fonts.fit_width(text, PAYOFF_W, &st);
        ui.fonts
            .draw_in(text, Rect::new(x, y, PAYOFF_W, 16.0), &st, Align::Left);
    } else {
        ui.fonts.draw_wrapped(
            text,
            Rect::new(x, y, PAYOFF_W, h),
            &st,
            Align::Left,
            Some(2),
        );
    }
    h
}

pub fn payoff_text(loc: &crate::settings::Locale, l: &sim::purchases::PayoffLine) -> String {
    let args: Vec<(String, String)> = l
        .args
        .iter()
        .map(|(k, v)| {
            let v = if let Some(key) = v.strip_prefix('@') {
                loc.tr_owned(key)
            } else if k == "money" {
                format_money(loc.lang, v.parse().unwrap_or(0))
            } else {
                v.clone()
            };
            (k.clone(), v)
        })
        .collect();
    let refs: Vec<(&str, &str)> = args.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    loc.trf(&l.key, &refs)
}
