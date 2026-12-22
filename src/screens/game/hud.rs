//! HUD: clock card (top-left), ticker (top-centre), resources (top-right), the dock
//! (bottom-left) and the speech bubble over a guest.

use macroquad::prelude::*;

use super::world_view::{self as wv, sim};
use super::{Ctx, GameScreen, Panel};
use crate::content::Content;
use crate::i18n::{format_decimal, format_money, format_money_delta};
use crate::settings::Locale;
use crate::ui::draw::{self, Paint, fill_rrect, glow_circle, hline, with_a};
use crate::ui::{
    Align, Anchor, Button, Flow, Glass, Icon, IconButton, RectExt, Ui, anchored, draw_icon,
};
use sim::{AgentRef, Phase};

/// World point → UI units.
pub fn world_to_ui(g: &GameScreen, ui: &Ui, p: Vec2) -> Vec2 {
    let s = (p - g.cam.center) * g.cam.zoom + vec2(screen_width(), screen_height()) / 2.0;
    s / ui.scale()
}

pub fn draw(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    clock_card(g, ui, cx);
    // the chips under the clock sit where the crew card opens: its glass would let them
    // show through (they come back when it closes)
    if g.panel != Some(Panel::Crew) {
        doors_chip(g, ui, cx);
        mood_chip(g, ui, cx);
        happening_chip(g, ui, cx);
    }
    // the side cards first: the ticker takes the room between them
    resources(g, ui, cx);
    ticker(g, ui, cx);
    dock(g, ui, cx);
}

/// Progressive disclosure: in the story, a HUD entry arrives with its feature instead of
/// crowding the first night (the solo nights 1–2 need neither the crew nor the duties board;
/// the book, building, the camera and the back step come on the second day/night). The
/// hotkeys always work, the sandbox and later nights show everything, and an entry that has
/// just arrived glows softly ("new") on that night until it is opened once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reveal {
    Crew,
    Duties,
    Build,
    Book,
    Camera,
    Backstep,
}

impl Reveal {
    fn id(self) -> &'static str {
        match self {
            Reveal::Crew => "crew",
            Reveal::Duties => "duties",
            Reveal::Build => "build",
            Reveal::Book => "book",
            Reveal::Camera => "camera",
            Reveal::Backstep => "backstep",
        }
    }

    /// The story night it first shows on.
    fn night(self) -> u32 {
        match self {
            Reveal::Crew | Reveal::Duties => sim::FIRST_HIRE_NIGHT,
            Reveal::Build | Reveal::Book | Reveal::Camera | Reveal::Backstep => 2,
        }
    }

    /// Is it on the HUD?
    pub fn shown(self, g: &GameScreen) -> bool {
        let w = &g.world;
        if w.mode() != sim::Mode::Story || w.night() >= self.night() {
            return true;
        }
        match self {
            // a helper (or a candidate) means the crew has arrived, whatever the night
            Reveal::Crew | Reveal::Duties => {
                w.staff().iter().any(|s| !s.owner) || !w.candidates().is_empty()
            }
            _ => false,
        }
    }

    /// Just arrived tonight (or today) and not opened yet: the soft "new" glow.
    pub fn is_new(self, g: &GameScreen) -> bool {
        g.world.mode() == sim::Mode::Story
            && g.world.night() == self.night()
            && !g.extra.reveals_seen.iter().any(|s| s == self.id())
    }

    /// Opened once: the glow goes for good.
    pub fn seen(self, g: &mut GameScreen) {
        if self.is_new(g) {
            g.extra.reveals_seen.push(self.id().to_string());
        }
    }
}

/// The "new" glow around an entry that has just arrived: a breathing amber edge and a dot.
pub fn new_glow(ui: &Ui, r: Rect) {
    let t = &ui.theme;
    let k = crate::ui::motion::pulse(ui.time() as f32 * 2.4);
    fill_rrect(r.grow(2.0), 9.0, with_a(t.amber, 0.06 + 0.08 * k));
    draw::stroke_rrect(r.grow(1.0), 8.0, 1.5, with_a(t.amber, 0.35 + 0.4 * k));
    let dot = vec2(r.right() - 3.0, r.y + 3.0);
    glow_circle(dot, 7.0, with_a(t.amber, 0.35 * k));
    draw_circle(dot.x, dot.y, 3.0, t.amber);
}

fn weekday_short(w: crate::content::Weekday) -> String {
    format!("ui.weekday.{}", w.id())
}

fn clock_card(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    let t = ui.theme.clone();
    let loc = cx.loc;
    // content-sized: a larger text size widens the card instead of pushing the weekday
    // under the speed buttons (4 × 28 + gaps on the right)
    let (clock, sub) = {
        let w = &g.world;
        let wd = loc.tr_owned(&weekday_short(w.weekday()));
        (
            w.clock_label(),
            loc.trf(
                "ui.hud.day_night",
                &[("weekday", &wd), ("night", &w.night().to_string())],
            ),
        )
    };
    let cw = ui.fonts.measure(&clock, &t.clock());
    let sw = ui.fonts.measure(&sub, &t.small());
    let width = (42.0 + cw + 8.0 + sw + 10.0 + 118.0 + 12.0).clamp(340.0, 420.0);
    let r = anchored(ui.screen(), Anchor::TopLeft, vec2(width, 64.0), 12.0);
    g.anchors.push(("hud.clock", r));
    ui.glass(r, &Glass::hud());
    let speed = g.speed;
    let w = &g.world;
    let day = w.phase() == Phase::Day;
    draw_icon(
        if day { Icon::Sun } else { Icon::Moon },
        vec2(r.x + 24.0, r.y + 26.0),
        18.0,
        if day { t.amber } else { t.indigo_300 },
    );
    // 21:00 in the day, 21:30→22:00 in the preparation half hour, then the night clock
    ui.fonts.draw(&clock, r.x + 42.0, r.y + 34.0, &t.clock());
    let sub_x = r.x + 50.0 + cw;
    ui.fonts.draw_in(
        &sub,
        Rect::new(
            sub_x,
            r.y + 20.0,
            (r.right() - 12.0 - 118.0 - 6.0 - sub_x).max(20.0),
            18.0,
        ),
        &t.small(),
        Align::Left,
    );
    // speed buttons
    let mut speed_click = None;
    let mut fr = Flow::row_rev(Rect::new(r.x, r.y + 12.0, r.w - 12.0, 28.0), 2.0);
    let tips = [
        loc.tr("ui.speed.pause"),
        loc.tr("ui.speed.normal"),
        loc.tr("ui.speed.fast"),
        loc.tr("ui.speed.faster"),
    ];
    for (i, ic) in [Icon::Faster, Icon::Fast, Icon::Play, Icon::Pause]
        .iter()
        .enumerate()
    {
        let idx = 3 - i;
        let b = IconButton::ghost()
            .size(16.0)
            .selected(speed as usize == idx)
            .disabled(day)
            .tooltip(tips[idx]);
        if ui
            .icon_button(("speed", idx), fr.next(28.0), *ic, &b)
            .clicked
        {
            speed_click = Some(idx as u8);
        }
    }
    // the evening's progress, 21:30 → 06:30: the preparation and the closing half hour
    // (lavender, doors closed), the door ticks at 22:00 and 06:00, train markers, dawn
    let bar = Rect::new(r.x + 14.0, r.bottom() - 14.0, r.w - 28.0, 5.0);
    let span = sim::evening_span() as f32;
    let at = |m: i32| bar.x + bar.w * (m + sim::PREP_MINUTES as i32) as f32 / span;
    let prog = w.evening_progress();
    fill_rrect(bar, 2.5, Color::new(1.0, 1.0, 1.0, 0.08));
    let prep = Rect::new(bar.x, bar.y, at(0) - bar.x, bar.h);
    fill_rrect(prep, 2.5, with_a(t.indigo_300, 0.14));
    let close_x = at(sim::NIGHT_MINUTES as i32);
    let closing = Rect::new(close_x, bar.y, bar.right() - close_x, bar.h);
    fill_rrect(closing, 2.5, with_a(t.indigo_300, 0.14));
    let fb = Rect::new(bar.x, bar.y, bar.w * prog, bar.h);
    if prog > 0.0 {
        fill_rrect(fb, 2.5, Paint::horizontal(bar, t.violet, t.indigo_300));
    }
    for door_x in [at(0), close_x] {
        draw::vline(door_x, bar.y - 2.0, bar.bottom() + 2.0, with_a(WHITE, 0.45));
    }
    let dawn = Rect::new(at(420), bar.y, close_x - at(420), bar.h);
    fill_rrect(
        dawn,
        2.5,
        Paint::horizontal(dawn, with_a(t.amber, 0.0), with_a(t.amber, 0.45)),
    );
    let now = w.minutes_since_open();
    for tr in &cx.content.trains.trains {
        let m = tr.arrives.minutes_since_open();
        // (a train cut from tonight's holiday timetable isn't on the line)
        if !(-(sim::PREP_MINUTES as i32)..480).contains(&m) || !w.train_runs(cx.content, &tr.id) {
            continue;
        }
        let x = at(m);
        // the station's chime, also seen (playable muted): from the chime a minute before
        // until the train is in, its marker lifts a small train over a soft amber glow
        if !day && (0..=1).contains(&(m - now)) && super::sound::train_due(g, cx.content, m) {
            let c = vec2(x, bar.y - 11.0);
            let k = crate::ui::motion::pulse(ui.time() as f32 * 4.0);
            glow_circle(c, 9.0, with_a(t.amber, 0.25 + 0.25 * k));
            draw::fill_circle(c, 6.0, with_a(t.ink, 0.9));
            draw::stroke_circle(c, 6.0, 1.1, with_a(t.amber, 0.9));
            draw_icon(Icon::Train, c, 8.0, t.amber);
        }
        draw::fill_convex(
            &[
                vec2(x - 3.0, bar.y - 6.0),
                vec2(x + 3.0, bar.y - 6.0),
                vec2(x, bar.y - 2.0),
            ],
            Paint::Solid(with_a(t.amber, 0.8)),
        );
    }
    if !day {
        let knob = vec2(fb.right(), bar.center_y());
        glow_circle(knob, 10.0, with_a(t.indigo_300, 0.5));
        draw::fill_circle(knob, 4.5, WHITE);
    }
    if let Some(s) = speed_click {
        g.set_speed(s);
    }
}

/// The two quiet halves: a chip beside the atmosphere meter. Before the doors open
/// (21:30–22:00) "Doors at 22:00" + "Open the doors [O]"; at 21:59 the clock waits for her and
/// the button turns primary ("The café is waiting for you"). In the closing half hour
/// (06:00–06:30) "Closing up" + "Count the till [O]" — the closing's last step, the night
/// ends with it; primary once the rest of the list is done or the clock waits at 06:29, and
/// "Counting the till…" while she's on it.
fn doors_chip(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    let w = &g.world;
    let (prep, closing) = (w.in_prep(), w.in_closing());
    if !(prep || closing) || w.playing_cutscene().is_some() {
        return;
    }
    let content = cx.content;
    let has_till = content
        .app
        .checklists
        .iter()
        .any(|c| c.id == sim::TILL_ITEM);
    let hers = closing && w.karolina_checklist_slot(sim::TILL_ITEM).is_some();
    let counted = closing && w.till_counted();
    // the opening list is all ticked: nothing left to prepare, so the doors chip invites
    // opening now instead of leaving the player idle until 21:59
    let ready = prep && {
        let opening = |id: &str| {
            content
                .app
                .checklists
                .iter()
                .any(|c| c.id == id && c.list == crate::content::ChecklistKind::Opening)
        };
        let mut items = w.app().checklist.iter().filter(|c| opening(&c.id));
        let mut any = false;
        items.all(|c| {
            any = true;
            c.done
        }) && any
    };
    let waiting = w.waiting_for_doors()
        || ready
        || (w.waiting_to_close() && !hers && !counted)
        || (closing && has_till && w.closing_rest_done(content) && !hers && !counted);
    let t = ui.theme.clone();
    let loc = cx.loc;
    let (label, note, tip) = if prep {
        (
            loc.tr("prep.hud.open_now"),
            if waiting {
                loc.tr("prep.hud.waiting")
            } else {
                loc.tr("prep.hud.doors_at")
            },
            loc.tr("prep.hud.open_now_tip"),
        )
    } else if has_till {
        (
            loc.tr("close.hud.count_till"),
            if hers || counted {
                loc.tr("close.hud.counting")
            } else if waiting {
                loc.tr("close.hud.till_waiting")
            } else {
                loc.tr("close.hud.closing")
            },
            loc.tr("close.hud.count_till_tip"),
        )
    } else {
        (
            loc.tr("close.hud.close_up"),
            if waiting {
                loc.tr("close.hud.waiting")
            } else {
                loc.tr("close.hud.closing")
            },
            loc.tr("close.hud.close_up_tip"),
        )
    };
    let key = crate::settings::keys::label(crate::settings::keys::Action::Doors);
    let icon = if closing && has_till {
        Icon::CashRegister
    } else {
        Icon::Door
    };
    let mut b = Button::new(label)
        .icon(icon)
        .shortcut(&key)
        .tooltip(tip)
        .disabled(hers || counted);
    b = if waiting { b.primary() } else { b.secondary() };
    let bw = ui.button_width(&b);
    let st = t.small().color(if waiting { t.text } else { t.text_dim });
    let nw = ui.fonts.measure(note, &st);
    let size = crate::ui::handson::ATMO_SIZE;
    let r = Rect::new(
        12.0 + size.x + 8.0,
        12.0 + 64.0 + 6.0,
        nw + bw + 22.0,
        size.y,
    );
    g.anchors.push(("hud.open_doors", r));
    ui.glass(r, &Glass::hud().radius(8.0));
    if waiting {
        // a soft breathing ring: this is the thing to press
        let a = if crate::ui::motion::calm() {
            0.35
        } else {
            0.25 + 0.2 * (ui.time() as f32 * 3.0).sin().abs()
        };
        draw::stroke_rrect(r, 8.0, 1.5, with_a(t.amber, a));
    }
    ui.fonts
        .draw(note, r.x + 12.0, ui.fonts.baseline_in(r, &st), &st);
    let br = Rect::new(r.right() - bw - 4.0, r.y + 4.0, bw, r.h - 8.0);
    if ui.button("open_doors", br, &b).clicked {
        if prep {
            let _ = g.command(cx.content, sim::Command::OpenDoors);
        } else {
            g.count_till(cx.content);
        }
    }
}

/// Grandma's lamp in the window in a few lines (the HUD chip's and build mode's tooltip): its
/// name and story, its battery (a power cut doesn't put it out), and that it stays put.
pub fn window_lamp_story(loc: &Locale) -> String {
    format!(
        "{}\n{}\n{}",
        loc.trf(
            "lamp.window.chip_tip",
            &[
                ("name", &loc.tr_owned("lamp.window.name")),
                ("desc", &loc.tr_owned("lamp.window.desc")),
            ],
        ),
        loc.tr("lamp.window.battery"),
        loc.tr("bux.in_use.fixed"),
    )
}

/// Grandma's lamp in the window — "the light" of the story: a small chip in the story's
/// nights, "Window lamp · on/off" with a tiny lamp that glows when it is lit. The tooltip
/// names it and tells its story; a click shows the lamp (0.3.1: "which light is the game
/// talking about?"). In the column under the atmosphere meter, beside the camera and
/// "Step out back" (the ticket rail keeps clear of it).
pub fn lamp_chip(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    let w = &g.world;
    let content = cx.content;
    let night = w.phase() == sim::Phase::Night || w.in_prep();
    if w.mode() != sim::Mode::Story || !night || w.playing_cutscene().is_some() {
        return;
    }
    let Some(lamp) = w
        .window_light(content)
        .and_then(|uid| w.furniture_by_uid(uid))
        .map(|p| {
            (
                vec2(p.x as f32 + 0.5, p.y as f32 + 0.5) * crate::map::TILE,
                p.on,
            )
        })
    else {
        return;
    };
    // on its battery in a power cut, like the picture
    let on = lamp.1;
    let t = ui.theme.clone();
    let loc = cx.loc;
    let label = loc.tr_owned("lamp.window.chip");
    let state = loc.tr_owned(if on {
        "lamp.window.on"
    } else {
        "lamp.window.off"
    });
    let st = t.small().color(t.text);
    let st2 = t.small().color(if on { t.amber } else { t.text_dim });
    let (lw, sw) = (
        ui.fonts.measure(&label, &st),
        ui.fonts.measure(&state, &st2),
    );
    let size = crate::ui::handson::ATMO_SIZE;
    let row = g
        .anchors
        .iter()
        .find(|a| a.0 == "hud.atmosphere")
        .map_or(12.0 + 64.0 + 6.0 + size.y + 6.0, |a| a.1.bottom() + 6.0);
    let x = g
        .anchors
        .iter()
        .filter(|a| matches!(a.0, "hud.camera" | "hud.backstep") && (a.1.y - row).abs() < 8.0)
        .map(|a| a.1.right() + 6.0)
        .fold(12.0, f32::max);
    let r = Rect::new(x, row, 30.0 + lw + 6.0 + sw + 12.0, 30.0);
    g.anchors.push(("hud.window_lamp", r));
    ui.glass(r, &Glass::hud().radius(8.0));
    // a tiny floor lamp: shade, pole, foot — glowing when lit
    let c = vec2(r.x + 16.0, r.center_y());
    if on {
        let a = 0.22 + 0.06 * crate::ui::motion::wave(ui.time() as f32 * 1.7);
        draw_circle(c.x, c.y - 3.0, 9.0, with_a(t.amber, a));
    }
    let shade = if on { t.amber } else { t.text_dim };
    draw_triangle(
        vec2(c.x - 3.0, c.y - 8.0),
        vec2(c.x + 3.0, c.y - 8.0),
        vec2(c.x + 6.0, c.y - 2.0),
        shade,
    );
    draw_triangle(
        vec2(c.x - 3.0, c.y - 8.0),
        vec2(c.x + 6.0, c.y - 2.0),
        vec2(c.x - 6.0, c.y - 2.0),
        shade,
    );
    draw_line(c.x, c.y - 2.0, c.x, c.y + 6.0, 1.5, t.text_dim);
    draw_line(c.x - 3.5, c.y + 6.5, c.x + 3.5, c.y + 6.5, 1.5, t.text_dim);
    let base = ui.fonts.baseline_in(r, &st);
    ui.fonts.draw(&label, r.x + 30.0, base, &st);
    ui.fonts.draw(&state, r.x + 30.0 + lw + 6.0, base, &st2);
    let resp = ui.interact(ui.id("hud_window_lamp"), r);
    let tip = format!(
        "{}\n{}",
        window_lamp_story(&loc),
        loc.tr("lamp.window.chip_click")
    );
    ui.tooltip(&resp, &tip);
    if resp.clicked {
        g.cam_target = Some(lamp.0);
    }
}

/// The evening mood (`sim::rituals`): a small chip by the clock from 21:30 until the mood
/// ends (23:00) — "Mood 4/7", one point per opening item done by hand; the tooltip says what
/// it does. In the preparation half hour it shows at 0 too (an invitation), then only once
/// there is a mood. Beside the doors chip while that one shows.
fn mood_chip(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    let w = &g.world;
    let m = w.ritual_mood(cx.content);
    if !m.active || w.playing_cutscene().is_some() || (m.points == 0 && !w.in_prep()) {
        return;
    }
    let t = ui.theme.clone();
    let loc = cx.loc;
    let label = loc.trf(
        "rituals.mood.chip",
        &[("n", &m.points.to_string()), ("max", &m.max.to_string())],
    );
    let st = t
        .small()
        .color(if m.points > 0 { t.text } else { t.text_dim });
    let size = crate::ui::handson::ATMO_SIZE;
    let x = g
        .anchors
        .iter()
        .find(|a| a.0 == "hud.open_doors")
        .map_or(12.0 + size.x + 8.0, |a| a.1.right() + 6.0);
    let r = Rect::new(
        x,
        12.0 + 64.0 + 6.0,
        ui.fonts.measure(&label, &st) + 40.0,
        size.y,
    );
    g.anchors.push(("hud.mood", r));
    ui.glass(r, &Glass::hud().radius(8.0));
    let heart = if m.points > 0 { t.amber } else { t.text_dim };
    draw_icon(Icon::Hand, vec2(r.x + 16.0, r.center_y()), 14.0, heart);
    ui.fonts
        .draw(&label, r.x + 28.0, ui.fonts.baseline_in(r, &st), &st);
    let resp = ui.interact(ui.id("hud_mood"), r);
    let tip = if m.points == 0 {
        loc.tr_owned("rituals.mood.tip_empty")
    } else {
        let pct = |v: f32| ((v - 1.0) * 100.0).round().max(0.0).to_string();
        loc.trf(
            "rituals.mood.tip",
            &[
                ("n", &m.points.to_string()),
                ("max", &m.max.to_string()),
                ("time", &wv::clock_of_minute(m.until)),
                ("patience", &pct(m.patience)),
                ("tips", &pct(m.tips)),
            ],
        )
    };
    ui.tooltip(&resp, &tip);
}

/// What the top ticker shows: the latest log line, or the day / empty-log line when there is
/// none. On the first day a restoration can start, Karolina's hint stays there until the
/// Restore panel is opened (QA 2026-12-17: the day's new wishes pushed it out at once); on
/// the town gift's first day, its own line.
pub(crate) fn ticker_line(g: &GameScreen, loc: &Locale) -> (Icon, String, String) {
    if super::restore_ui::row_glows(g) {
        let (icon, line) = super::restore_ui::glow_hint(g, loc);
        return (icon, String::new(), line);
    }
    match g.ticker.last() {
        Some(tk) => (tk.icon, tk.time.clone(), tk.text.clone()),
        None => (
            Icon::Moon,
            String::new(),
            if g.world.phase() == Phase::Day {
                loc.tr_owned("ui.ticker.day")
            } else {
                loc.tr_owned("ui.log.empty")
            },
        ),
    }
}

/// Sandbox town life: tonight's happening and how far along it is ("Exam week · 3/8"),
/// beside the mood chip; emerald once met. The tooltip says what the town would love.
fn happening_chip(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    let w = &g.world;
    if w.phase() != sim::Phase::Night || w.playing_cutscene().is_some() {
        return;
    }
    let Some(v) = w.happening_tonight() else {
        return;
    };
    let Some(h) = sim::town_life::def(&v.id) else {
        return;
    };
    let t = ui.theme.clone();
    let loc = cx.loc;
    let name = loc.tr_owned(&h.name_key());
    let label = if v.met {
        format!("{name} · {}", loc.tr("town.hud.met"))
    } else {
        format!("{name} · {}/{}", v.done, v.goal)
    };
    let st = t.small().color(if v.met {
        t.emerald_400
    } else if v.missed {
        t.text_dim
    } else {
        t.text
    });
    let size = crate::ui::handson::ATMO_SIZE;
    let x = g
        .anchors
        .iter()
        .rev()
        .find(|a| a.0 == "hud.mood" || a.0 == "hud.open_doors")
        .map_or(12.0 + size.x + 8.0, |a| a.1.right() + 6.0);
    // (never wider than the room left of the ticker; a long name shrinks a little)
    let max_w = 340.0_f32.min(ui.screen().w * 0.3);
    let lw = ui.fonts.measure(&label, &st).min(max_w - 40.0);
    let r = Rect::new(x, 12.0 + 64.0 + 6.0, lw + 40.0, size.y);
    g.anchors.push(("hud.happening", r));
    ui.glass(r, &Glass::hud().radius(8.0));
    let icon_c = if v.met { t.emerald_400 } else { t.amber };
    draw_icon(
        if v.met { Icon::Star } else { Icon::Calendar },
        vec2(r.x + 16.0, r.center_y()),
        13.0,
        icon_c,
    );
    ui.fonts.draw_fit(
        &label,
        Rect::new(r.x + 28.0, r.y, r.w - 34.0, r.h),
        &st,
        Align::Left,
        0.75,
    );
    let resp = ui.interact(ui.id("hud_happening"), r);
    let goal = loc.trf(
        "town.goal.progress",
        &[
            ("goal", loc.tr(&h.goal_key())),
            ("done", &v.done.to_string()),
            ("n", &v.goal.to_string()),
        ],
    );
    let tip = if v.missed {
        format!("{goal}\n{}", loc.tr("town.hud.missed"))
    } else {
        format!("{}\n{goal}", loc.tr(&h.hint_key()))
    };
    ui.tooltip(&resp, &tip);
}

fn ticker(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    let t = ui.theme.clone();
    let loc = cx.loc;
    let s = ui.screen();
    // between the clock and the money cards (they grow with the text size)
    let side = |name: &str| g.anchors.iter().rev().find(|a| a.0 == name).map(|a| a.1);
    let left = side("hud.clock").map_or(364.0, |r| r.right() + 12.0);
    let right = side("hud.money").map_or(s.w - 364.0, |r| r.x - 12.0);
    // (narrower than 220 pt only at a large UI scale and text size together; as wide as
    // 720 pt where the room is, so a whole log line fits on one line)
    let w = (right - left).clamp(140.0, 720.0);
    let mut er = anchored(s, Anchor::Top, vec2(w, 32.0), 12.0);
    if er.x < left && er.right() <= right {
        er.x = left.min(right - w);
    } else if er.right() > right {
        er.x = (right - w).max(left);
    }
    g.anchors.push(("hud.ticker", er));
    // glass before interact: a region declared after `interact` blocks it next frame
    ui.glass(er, &Glass::hud().radius(8.0));
    let resp = ui.interact(ui.id("ticker"), er);
    if resp.hovered {
        fill_rrect(er, 8.0, with_a(t.indigo, 0.08));
    }
    let (icon, time, text) = ticker_line(g, &loc);
    draw_icon(icon, vec2(er.x + 18.0, er.center_y()), 16.0, t.violet_400);
    let mut x = er.x + 34.0;
    if !time.is_empty() {
        let st = t.number().size(12.0).color(t.text_disabled);
        x += ui.fonts.draw(&time, x, ui.fonts.baseline_in(er, &st), &st) + 8.0;
    }
    // a long line (a train announcement in Russian) shrinks a little, then wraps onto two
    // lines; only if even that doesn't fit (a large UI scale / text size) it glides slowly
    // to its end and back. Never cut mid-word; the tooltip has it whole.
    let text_w = er.right() - 44.0 - x;
    // (a tighter line box: two lines sit inside the 32 pt card with room to breathe)
    let st = t.body_medium().line_height(1.2);
    let small = ui.fonts.fit_width(&text, text_w, &st);
    let box_r = Rect::new(x, er.y + 1.0, text_w, er.h - 2.0);
    let over = ui.fonts.measure(&text, &small) - text_w;
    let two_lines = over > 0.5
        && small.line_h() * 2.0 <= box_r.h + 1.0
        && ui.fonts.wrap(&text, text_w, &small).len() <= 2;
    if over > 0.5 && !two_lines {
        const SPEED: f32 = 28.0; // pt per second
        const REST: f32 = 1.6; // s at each end
        let run = over / SPEED;
        let period = 2.0 * REST + 2.0 * run;
        let k = (ui.time() as f32) % period;
        let off = if k < REST {
            0.0
        } else if k < REST + run {
            (k - REST) * SPEED
        } else if k < 2.0 * REST + run {
            over
        } else {
            over - (k - 2.0 * REST - run) * SPEED
        };
        ui.push_clip(box_r);
        ui.fonts.draw(
            &text,
            x - off.clamp(0.0, over),
            ui.fonts.baseline_in(box_r, &small),
            &small,
        );
        ui.pop_clip();
    } else {
        // one line, or two at the smaller size
        ui.fonts.draw_fit(&text, box_r, &st, Align::Left, 0.85);
    }
    let long = over > 0.5;
    draw::vline(er.right() - 40.0, er.y + 8.0, er.bottom() - 8.0, t.divider);
    ui.keycap(
        vec2(er.right() - 30.0, er.center_y()),
        &crate::settings::keys::label(crate::settings::keys::Action::Log),
        false,
    );
    if resp.clicked {
        g.panel = if g.panel == Some(Panel::Log) {
            None
        } else {
            Some(Panel::Log)
        };
    }
    if long {
        ui.tooltip(&resp, &format!("{text}\n{}", loc.tr("ui.ticker.open_log")));
    } else {
        ui.tooltip(&resp, loc.tr("ui.ticker.open_log"));
    }
}

/// Seats in the café (guest capacity).
pub fn capacity(content: &Content, w: &sim::World) -> u32 {
    w.furniture()
        .iter()
        .filter_map(|p| content.furniture_def(&p.def))
        .map(|d| d.seats)
        .sum()
}

fn resources(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    let t = ui.theme.clone();
    let loc = cx.loc;
    let w = &g.world;
    // every text is measured first: the card is as wide as its texts need (340 pt at the
    // default text size, a little wider at 130 %), nothing is cut
    let money = format_money(loc.lang, w.money());
    let money_st = t
        .h1()
        .color(if w.money() < 0 { t.red_400 } else { t.amber })
        .tabular();
    let stars = w.reputation() / 20.0;
    let rep = format_decimal(loc.lang, stars, 1);
    let rep_st = t.h2().tabular();
    let delta = (w.reputation() - w.tonight().reputation_start) / 20.0;
    let delta_txt = (w.phase() == Phase::Night && delta.abs() >= 0.05).then(|| {
        format!(
            "{}{}",
            if delta > 0.0 { "+" } else { "−" },
            format_decimal(loc.lang, delta.abs(), 1)
        )
    });
    let cap = capacity(cx.content, w);
    let gv = loc.trf(
        "ui.hud.guests_value",
        &[
            ("count", &w.seats_taken().to_string()),
            ("cap", &cap.to_string()),
        ],
    );
    let small = t.small();
    let net = w.tonight().revenue + w.tonight().tips;
    let line = if w.phase() == Phase::Night {
        loc.trf(
            "ui.hud.tonight",
            &[("money", &format_money_delta(loc.lang, net))],
        )
    } else {
        loc.trf(
            "ui.hud.debt",
            &[("money", &format_money(loc.lang, w.debt()))],
        )
    };
    let q = loc.trf("ui.hud.queue", &[("n", &w.queue_len().to_string())]);
    // a cold night says so (snow, storm: guests want warm drinks and soup and sit away from
    // the door — `handson.ron` → `cold_night`, the wishes' own weather conditions)
    let cold = cx.content.handson.tuning.cold_night.is_cold(w.weather());
    let weather_owned = if cold && w.phase() == Phase::Night {
        loc.trf(
            "ui.hud.weather_cold",
            &[("weather", loc.tr(wv::weather_key(w.weather())))],
        )
    } else {
        loc.tr_owned(wv::weather_key(w.weather()))
    };
    let weather = weather_owned.as_str();
    let m = |s: &str, st: &crate::ui::TextStyle| ui.fonts.measure(s, st);
    let (mw, rw, gw) = (
        m(&money, &money_st),
        m(&rep, &rep_st),
        m(&gv, &t.h2().tabular()),
    );
    let dw = delta_txt.as_ref().map_or(0.0, |d| m(d, &t.key()) + 4.0);
    let (lw, qw, ww) = (m(&line, &small), m(&q, &small), m(weather, &small));
    let top_need = 38.0 + mw + 20.0 + 12.0 + rw + dw + 16.0 + 12.0 + gw + 16.0;
    let bottom_need = 14.0 + lw + 14.0 + qw + 14.0 + 12.0 + ww + 12.0;
    let width = top_need.max(bottom_need).clamp(340.0, 440.0);
    let rr = anchored(ui.screen(), Anchor::TopRight, vec2(width, 64.0), 12.0);
    g.anchors.push(("hud.money", rr));
    ui.glass(rr, &Glass::hud());
    let base = rr.y + 30.0;
    draw_icon(Icon::Money, vec2(rr.x + 22.0, base - 5.0), 18.0, t.amber);
    let mw = ui.fonts.draw(&money, rr.x + 38.0, base, &money_st);
    let money_r = Rect::new(rr.x + 8.0, rr.y + 8.0, mw + 40.0, 30.0);
    let mresp = ui.interact(ui.id("money_tip"), money_r);
    let debt_tip = if w.debt() > 0 {
        loc.trf(
            "ui.hud.debt",
            &[("money", &format_money(loc.lang, w.debt()))],
        )
    } else {
        loc.tr_owned("ui.hud.money")
    };
    ui.tooltip(&mresp, &debt_tip);
    let mut x = rr.x + 46.0 + mw + 12.0;
    draw_icon(Icon::Star, vec2(x, base - 5.0), 16.0, t.amber);
    x += 12.0;
    let rw = ui.fonts.draw(&rep, x, base, &rep_st);
    let rresp = ui.interact(
        ui.id("rep_tip"),
        Rect::new(x - 20.0, rr.y + 8.0, rw + 24.0, 30.0),
    );
    ui.tooltip(&rresp, loc.tr("ui.hud.reputation"));
    if let Some(txt) = &delta_txt {
        let c = if delta > 0.0 {
            t.emerald_400
        } else {
            t.red_400
        };
        ui.fonts.draw(txt, x + rw + 4.0, base, &t.key().color(c));
    }
    x = (rr.right() - 16.0 - gw - 12.0).min(rr.right() - 86.0);
    draw_icon(Icon::User, vec2(x, base - 5.0), 16.0, t.text_dim);
    ui.fonts.draw(&gv, x + 12.0, base, &t.h2().tabular());
    let gresp = ui.interact(
        ui.id("guests_tip"),
        Rect::new(x - 10.0, rr.y + 8.0, gw + 24.0, 30.0),
    );
    ui.tooltip(&gresp, loc.tr("ui.hud.guests"));
    hline(rr.x + 12.0, rr.right() - 12.0, rr.y + 40.0, t.divider);
    // the second line flows: tonight's money · the queue · the weather
    let mut x = rr.x + 14.0;
    let lw = lw.min(rr.w * 0.5);
    ui.fonts.draw_in(
        &line,
        Rect::new(x, rr.y + 44.0, lw, 16.0),
        &small.color(if w.phase() == Phase::Night {
            t.emerald_400
        } else {
            t.text_dim
        }),
        Align::Left,
    );
    x += lw + 14.0;
    ui.fonts
        .draw_in(&q, Rect::new(x, rr.y + 44.0, qw, 16.0), &small, Align::Left);
    x += qw + 14.0;
    let wet = w.weather().is_wet();
    let snow = w.weather() == crate::content::Weather::Snow;
    draw_icon(
        if snow {
            Icon::Snowflake
        } else if wet {
            Icon::Rain
        } else {
            Icon::Moon
        },
        vec2(x + 6.0, rr.y + 52.0),
        14.0,
        t.indigo_300,
    );
    let weather_r = Rect::new(
        x + 18.0,
        rr.y + 44.0,
        (rr.right() - 10.0 - x - 18.0).max(10.0),
        16.0,
    );
    ui.fonts.draw_in(
        weather,
        weather_r,
        &small.color(if cold { t.indigo_300 } else { small.color }),
        Align::Left,
    );
    // what the weather does to the night, on hover
    let tip = if cold {
        Some("ui.hud.weather_tip.cold")
    } else if wet {
        Some("ui.hud.weather_tip.wet")
    } else if w.weather() == crate::content::Weather::Fog {
        Some("ui.hud.weather_tip.fog")
    } else {
        None
    };
    if let Some(tip) = tip.filter(|_| w.phase() == Phase::Night) {
        let resp = ui.interact(
            ui.id("weather_tip"),
            Rect::new(x - 4.0, rr.y + 42.0, weather_r.right() - x + 4.0, 20.0),
        );
        ui.tooltip(&resp, loc.tr(tip));
    }
}

fn dock(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    let loc = cx.loc;
    let pending = pending_requests(&g.world);
    // the keycaps follow Settings → Controls
    use crate::settings::keys::{Action as A, label};
    let (kc, kh, kt, kb, kl, kk) = (
        label(A::Crew),
        label(A::Duties),
        label(A::App),
        label(A::Build),
        label(A::Log),
        label(A::Book),
    );
    let items = [
        (Icon::Crew, "ui.toolbar.crew", kc.as_str(), Panel::Crew),
        (
            Icon::Priorities,
            "ui.duties.title",
            kh.as_str(),
            Panel::Duties,
        ),
        (Icon::Phone, "ui.toolbar.app", kt.as_str(), Panel::App),
        (Icon::Build, "ui.toolbar.build", kb.as_str(), Panel::Build),
        (Icon::Log, "ui.toolbar.log", kl.as_str(), Panel::Log),
    ];
    let anchor_names = [
        "dock.crew",
        "dock.duties",
        "dock.app",
        "dock.build",
        "dock.log",
    ];
    // progressive disclosure: the crew, the duties board and building arrive with their
    // feature (the hotkeys work all along)
    let reveal = |p: Panel| match p {
        Panel::Crew => Some(Reveal::Crew),
        Panel::Duties => Some(Reveal::Duties),
        Panel::Build => Some(Reveal::Build),
        _ => None,
    };
    let shown: Vec<bool> = items
        .iter()
        .map(|it| reveal(it.3).is_none_or(|r| r.shown(g)))
        .collect();
    let book_shown = Reveal::Book.shown(g);
    // the room on the bottom row: the day's lone "Start the night" button takes its right end
    // when a big panel replaces the day card (`day::start_button_width`)
    let reserve = super::day::start_button_width(g, ui, cx).map_or(0.0, |w| w + 20.0);
    let avail = ui.screen().w - 12.0 - 4.0 - reserve;
    // a large UI scale / text size on a small screen: the keycaps go first, then the labels
    // (icon buttons with the name in the tooltip) — never under the Start button
    let fit = DockFit::pick(|fit| {
        let w = |ic: Icon, l: &str, k: &str| fit.width(ui, &fit.button(loc.tr(l), ic, k));
        let n = shown.iter().filter(|s| **s).count() + usize::from(book_shown);
        items
            .iter()
            .zip(&shown)
            .filter(|(_, s)| **s)
            .map(|((ic, l, k, _), _)| w(*ic, l, k))
            .sum::<f32>()
            + if book_shown {
                w(Icon::Book, "ui.toolbar.book", &kk)
            } else {
                0.0
            }
            + 4.0 * n as f32
            + 36.0
            + 32.0
            <= avail
    });
    let widths: Vec<f32> = items
        .iter()
        .map(|(ic, l, k, _)| fit.width(ui, &fit.button(loc.tr(l), *ic, k)))
        .collect();
    let book_w = fit.width(ui, &fit.button(loc.tr("ui.toolbar.book"), Icon::Book, &kk));
    let n = shown.iter().filter(|s| **s).count() + usize::from(book_shown);
    let total: f32 = widths
        .iter()
        .zip(&shown)
        .filter(|(_, s)| **s)
        .map(|(w, _)| *w)
        .sum::<f32>()
        + if book_shown { book_w } else { 0.0 }
        + 4.0 * n as f32
        + 36.0
        + 32.0;
    let tb = anchored(ui.screen(), Anchor::BottomLeft, vec2(total, 36.0), 12.0);
    // (the whole bar, help and settings included: the mini-game card keeps clear of it)
    g.anchors.push(("dock", tb));
    ui.glass(tb, &Glass::hud());
    let mut fr = Flow::row(tb.inset(4.0), 4.0);
    for (i, ((ic, l, k, p), w)) in items.iter().zip(widths).enumerate() {
        if !shown[i] {
            continue;
        }
        let r = fr.next(w);
        g.anchors.push((anchor_names[i], r));
        let rv = reveal(*p);
        if g.panel == Some(*p)
            && let Some(rv) = rv
        {
            rv.seen(g);
        }
        if rv.is_some_and(|rv| rv.is_new(g)) {
            new_glow(ui, r);
        }
        if ui
            .button(
                ("dock", i),
                r,
                &fit.button(loc.tr(l), *ic, k).selected(g.panel == Some(*p)),
            )
            .clicked
        {
            g.panel = if g.panel == Some(*p) { None } else { Some(*p) };
        }
        if *p == Panel::App && pending > 0 {
            ui.badge(vec2(r.x + 22.0, r.y + 4.0), pending);
        }
    }
    // the recipe book is an overlay, not a panel
    if book_shown {
        if g.hands.book.is_some() {
            Reveal::Book.seen(g);
        }
        let book = fit
            .button(loc.tr("ui.toolbar.book"), Icon::Book, &kk)
            .selected(g.hands.book.is_some());
        let bw = fit.width(ui, &book);
        let br = fr.next(bw);
        g.anchors.push(("dock.book", br));
        if Reveal::Book.is_new(g) {
            new_glow(ui, br);
        }
        if ui.button(("dock", "book"), br, &book).clicked {
            g.open_book(None);
        }
    }
    let help_tip = loc.tr("ui.help.tip");
    if ui
        .icon_button(
            "help",
            fr.next(28.0),
            Icon::Info,
            &IconButton::ghost()
                .tooltip(help_tip)
                .selected(g.panel == Some(Panel::Help)),
        )
        .clicked
    {
        g.panel = if g.panel == Some(Panel::Help) {
            None
        } else {
            Some(Panel::Help)
        };
    }
    let menu_tip = loc.tr("ui.hud.menu_tip");
    if ui
        .icon_button(
            "menu",
            fr.next(28.0),
            Icon::Settings,
            &IconButton::ghost().tooltip(menu_tip),
        )
        .clicked
    {
        g.pause = Some(super::pause::PauseMenu::default());
    }
}

/// How much of a dock button shows: all of it, no keycap, or the icon alone (the name in
/// the tooltip) — the widest that fits the bottom row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DockFit {
    Full,
    NoKeys,
    Icons,
}

impl DockFit {
    /// The first of Full / NoKeys / Icons that `fits` (Icons when none does).
    pub(super) fn pick(mut fits: impl FnMut(DockFit) -> bool) -> DockFit {
        [DockFit::Full, DockFit::NoKeys]
            .into_iter()
            .find(|f| fits(*f))
            .unwrap_or(DockFit::Icons)
    }

    fn button<'a>(self, label: &'a str, icon: Icon, key: &'a str) -> Button<'a> {
        match self {
            DockFit::Full => Button::new(label).ghost().icon(icon).shortcut(key),
            DockFit::NoKeys => Button::new(label).ghost().icon(icon).tooltip(key),
            DockFit::Icons => Button::new("").ghost().icon(icon).tooltip(label),
        }
    }

    fn width(self, ui: &Ui, b: &Button) -> f32 {
        match self {
            DockFit::Icons => 32.0,
            _ => ui.button_width(b),
        }
    }
}

/// Requests waiting for the manager in the Shiftella app (still answerable).
pub fn pending_requests(w: &sim::World) -> u32 {
    w.open_requests()
}

/// Fallback bubble text for a guest who is not a regular.
pub fn guest_line(g: &GameScreen, content: &Content, guest: u32, loc: &Locale) -> String {
    let w = &g.world;
    let Some(gs) = w.guests().iter().find(|x| x.id == guest) else {
        return String::new();
    };
    let Some(p) = w.parties().iter().find(|p| p.id == gs.party) else {
        return String::new();
    };
    let name = super::guest_label::party_label(w, loc, guest);
    use sim::PartyState as S;
    let state = match p.state {
        S::Queue | S::WaitOrder => loc.tr_owned("ui.guest.waiting"),
        S::WaitFood => {
            let wish = p
                .wishes
                .first()
                .map(|m| loc.tr_owned(&format!("menu.{m}.name")))
                .unwrap_or_default();
            loc.trf("ui.guest.wants", &[("item", &wish)])
        }
        S::Eating => {
            let mood = if p.satisfaction >= 70.0 {
                loc.tr_owned("ui.guest.happy")
            } else if p.satisfaction >= 40.0 {
                loc.tr_owned("ui.guest.content")
            } else {
                loc.tr_owned("ui.guest.unhappy")
            };
            // a sofa or a stool shows (purchases)
            match super::purchases_ui::seat_line(w, content, loc, guest) {
                Some(seat) => format!("{mood} · {seat}"),
                None => mood,
            }
        }
        S::Arriving | S::Leaving => String::new(),
    };
    if state.is_empty() {
        name
    } else {
        format!("{name} · {state}")
    }
}

/// The speech bubble over a guest (hover = name/mood; click = mood line + Talk).
pub fn bubble(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    let content = cx.content;
    let loc = cx.loc;
    // hover bubble for guests when nothing is pinned
    if g.bubble.as_ref().is_none_or(|b| !b.pinned)
        && let Some(AgentRef::Guest(id)) = g.hovered
        && g.bubble
            .as_ref()
            .is_none_or(|b| b.agent != AgentRef::Guest(id))
    {
        let regular = is_regular(&g.world, id);
        let text = if regular {
            g.world
                .ambient_line_for(content, id)
                .map(|k| loc.tr_owned(&k))
                .unwrap_or_else(|| guest_line(g, content, id, &loc))
        } else {
            guest_line(g, content, id, &loc)
        };
        if !text.is_empty() {
            g.bubble = Some(super::Bubble {
                agent: AgentRef::Guest(id),
                text,
                talk: None,
                pinned: false,
                until: g.time + 0.6,
            });
        }
    }
    let Some(mut b) = g.bubble.clone() else {
        return;
    };
    b.text = super::resolve_text(&loc, &b.text);
    if b.text.is_empty() && b.talk.is_none() {
        return;
    }
    if g.time > b.until && !(g.hovered == Some(b.agent) && !b.pinned) {
        g.bubble = None;
        return;
    }
    let Some(mut head) = g.scene.head_of(b.agent, g.time) else {
        g.bubble = None;
        return;
    };
    // Karolina's queue chips sit right over her head: her bubble goes above them
    if g.world
        .karolina()
        .is_some_and(|k| b.agent == AgentRef::Staff(k.id))
        && g.world.phase() == sim::Phase::Night
        && !super::hands::karolina_acts(&g.world).is_empty()
    {
        let s = crate::render::world_icon_scale();
        head.y -= (crate::render::QUEUE_CHIP + crate::render::QUEUE_LIFT) * s;
    }
    let t = ui.theme.clone();
    let anchor = world_to_ui(g, ui, head);
    let style = t.body();
    let max_w = 260.0;
    let lines = ui.fonts.wrap(&b.text, max_w, &style);
    let text_w = lines
        .iter()
        .map(|l| ui.fonts.measure(l, &style))
        .fold(0.0, f32::max);
    let talk_label = loc.tr("ui.guest.talk");
    let talk_w = if b.talk.is_some() {
        ui.button_width(&Button::new(talk_label).primary().icon(Icon::Note))
    } else {
        0.0
    };
    let w = text_w.max(talk_w) + 24.0;
    let lh = style.line_h();
    let h = lines.len() as f32 * lh + 18.0 + if b.talk.is_some() { 34.0 } else { 0.0 };
    let mut r = Rect::new(anchor.x - w / 2.0, anchor.y - h - 12.0, w, h);
    // never under the top HUD / the ticket rail / the chips under them (the lamp, the mood,
    // tonight's jar…): then the bubble hangs below the head (QA 2026-12-17: with the door on
    // the platform side, a platform guest's line could sit under the chips at the top)
    let sh = ui.screen().h;
    // keep it on screen (a guest at the edge of the view); clamped first, so the HUD blocks
    // it is checked against are the ones over where it is drawn
    let sw = ui.screen().w;
    r.x = r.x.clamp(8.0, (sw - r.w - 8.0).max(8.0));
    // never under an open panel (drawn after it): beside it, or not at all (QA 2026-12-19: a
    // regular's line stuck out of the crew card's edge, cut in half). Sideways only, and before
    // the HUD check below, so the cards over its new place are the ones it keeps clear of
    if let Some(panel) = g.panel_rect {
        match bubble_beside_panel(r, panel, sw) {
            Some(moved) => r = moved,
            None => return,
        }
    }
    // never under the thank-you napkin (drawn before it, a tall card at a large text size):
    // it steps aside, as from the toasts (a platform guest's line lay over the card at 16:10);
    // checked again after the HUD check below may have moved it down
    let napkin = g.anchors.iter().find(|a| a.0 == "hud.napkin").map(|a| a.1);
    if let Some(n) = napkin {
        r = bubble_clear_of(r, n);
    }
    let top = g
        .anchors
        .iter()
        .filter(|a| {
            matches!(a.0, "hud.clock" | "hud.ticker" | "hud.money" | "rail")
                || (a.0.starts_with("hud.") && a.0 != "hud.napkin" && a.1.bottom() < sh * 0.3)
        })
        .filter(|a| a.1.x < r.right() && a.1.right() > r.x)
        .map(|a| a.1.bottom())
        .fold(0.0, f32::max);
    let below = r.y < top + 6.0;
    if below {
        // (a head itself under the HUD — zoomed in, a guest at the top of the view: the
        // bubble still clears the cards and chips instead of lying over the money card)
        r.y = (anchor.y + 70.0).max(top + 6.0);
        // hung below the head it may meet the open panel it was clear of above it (the
        // record picker under the rail: a regular's line ran under its edge)
        if let Some(panel) = g.panel_rect {
            match bubble_beside_panel(r, panel, sw) {
                Some(moved) => r = moved,
                None => return,
            }
        }
        if let Some(n) = napkin {
            r = bubble_clear_of(r, n);
        }
    }
    // never under the toasts (drawn after it): it steps aside (QA 2026-12-17: a regular's
    // line on the street was covered by a thank-you toast)
    if let Some(stack) = ui.toast_stack_rect() {
        r = bubble_clear_of(r, stack);
    }
    g.bubble_rect = Some(r);
    ui.glass(r, &Glass::tooltip().radius(10.0));
    // tail (towards the head, above or below; kept on the bubble when it stepped aside)
    let tx = anchor
        .x
        .clamp(r.x + 14.0, (r.right() - 14.0).max(r.x + 14.0));
    if below {
        draw::fill_convex(
            &[
                vec2(tx - 7.0, r.y + 1.0),
                vec2(tx, r.y - 9.0),
                vec2(tx + 7.0, r.y + 1.0),
            ],
            Paint::Solid(t.glass_top),
        );
    } else {
        draw::fill_convex(
            &[
                vec2(tx - 7.0, r.bottom() - 1.0),
                vec2(tx + 7.0, r.bottom() - 1.0),
                vec2(tx, r.bottom() + 9.0),
            ],
            Paint::Solid(t.glass_bottom),
        );
    }
    let mut y = r.y + 9.0 + lh * 0.78;
    for l in &lines {
        ui.fonts.draw(l, r.x + 12.0, y, &style.color(t.text));
        y += lh;
    }
    if let (Some(id), AgentRef::Guest(guest)) = (&b.talk, b.agent) {
        let br = Rect::new(r.x + 12.0, r.bottom() - 34.0, talk_w, 26.0);
        if ui
            .button(
                ("talk", guest),
                br,
                &Button::new(talk_label).primary().icon(Icon::Note),
            )
            .clicked
        {
            let _ = id;
            let _ = g.command(content, sim::Command::Talk { guest });
            g.bubble = None;
        }
    }
}

fn is_regular(w: &sim::World, guest: u32) -> bool {
    w.guests()
        .iter()
        .find(|x| x.id == guest)
        .and_then(|gs| w.parties().iter().find(|p| p.id == gs.party))
        .is_some_and(|p| p.regular.is_some())
}

/// A speech bubble `r` moved off the toast stack `stack`: beside it (to its left) when there
/// is room, else just above it. Untouched when they don't meet.
pub(crate) fn bubble_clear_of(mut r: Rect, stack: Rect) -> Rect {
    const GAP: f32 = 8.0;
    if !r.overlaps(&stack.grow(GAP / 2.0)) {
        return r;
    }
    let left = stack.x - GAP - r.w;
    if left >= GAP {
        r.x = left;
    } else {
        r.y = stack.y - GAP - r.h;
    }
    r
}

/// A speech bubble `r` moved off an open panel `panel` on a screen `sw` wide: to its right,
/// else to its left, at the same height; `None` when it fits on neither side (it waits until
/// the panel closes). Untouched when they don't meet.
pub(crate) fn bubble_beside_panel(mut r: Rect, panel: Rect, sw: f32) -> Option<Rect> {
    const GAP: f32 = 8.0;
    if !r.overlaps(&panel.grow(GAP / 2.0)) {
        return Some(r);
    }
    let right = panel.right() + GAP;
    let left = panel.x - GAP - r.w;
    if right + r.w <= sw - GAP {
        r.x = right;
    } else if left >= GAP {
        r.x = left;
    } else {
        return None;
    }
    Some(r)
}

#[cfg(test)]
mod bubble_tests {
    use super::*;

    /// QA 2026-12-19: Vera's line ran under the crew card and stuck out of its edge.
    #[test]
    fn a_bubble_steps_aside_from_an_open_panel() {
        let crew = Rect::new(12.0, 88.0, 340.0, 560.0);
        // half under the card: right of it, same height
        let r = bubble_beside_panel(Rect::new(250.0, 120.0, 240.0, 40.0), crew, 1280.0).unwrap();
        assert!(!r.overlaps(&crew));
        assert_eq!(r.y, 120.0);
        // clear of it: untouched
        let far = Rect::new(700.0, 300.0, 240.0, 40.0);
        assert_eq!(bubble_beside_panel(far, crew, 1280.0), Some(far));
        // a panel as wide as the screen: no room on either side, not drawn
        let wide = Rect::new(8.0, 500.0, 1264.0, 200.0);
        assert_eq!(
            bubble_beside_panel(Rect::new(300.0, 520.0, 240.0, 40.0), wide, 1280.0),
            None
        );
    }

    /// QA 2026-12-17: a regular's line on the street, under the toast stack.
    #[test]
    fn a_bubble_steps_aside_from_the_toasts() {
        let stack = Rect::new(1268.0, 740.0, 320.0, 140.0);
        // over the stack: to its left, at the same height
        let r = bubble_clear_of(Rect::new(1180.0, 760.0, 240.0, 40.0), stack);
        assert!(!r.overlaps(&stack));
        assert_eq!(r.y, 760.0);
        assert!(r.right() <= stack.x);
        // clear of it: untouched
        let far = Rect::new(400.0, 300.0, 240.0, 40.0);
        assert_eq!(bubble_clear_of(far, stack), far);
        // no room to the left: above it
        let narrow = Rect::new(60.0, 600.0, 320.0, 140.0);
        let r = bubble_clear_of(Rect::new(40.0, 650.0, 260.0, 40.0), narrow);
        assert!(!r.overlaps(&narrow));
        assert!(r.bottom() <= narrow.y);
    }
}
