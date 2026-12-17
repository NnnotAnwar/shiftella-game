//! Text: Inter in four weights, rasterised at physical pixels, sized in points.
//!
//! macroquad 0.4.16 already multiplies `font_size` by the window DPI inside
//! `draw_text_ex`, so we pass `font_size = pt × ui_scale` and
//! `font_scale = pt / font_size`: glyphs are rasterised at exactly the physical size
//! and laid out in UI units. Baselines are snapped to the pixel grid ⇒ crisp text.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

use macroquad::prelude::*;

use super::draw::{faded, snap};

/// Keeps a macroquad font's glyph atlas from growing in the middle of a batch.
///
/// macroquad caches glyphs lazily (on the first `draw_text_ex` / `measure_text` of a
/// character at a size) in one atlas texture per font. When a new glyph does not fit, the
/// atlas doubles and its GL texture is replaced. [`GlyphCache::prepare`] caches a string's new
/// glyphs *before* it is measured or drawn, after flushing what is batched so far, so the
/// atlas only ever grows between batches.
///
/// The black boxes in the Russian UI were a miniquad bug on top of this (a stale texture
/// binding cache when the replaced texture's GL name was reused); it is fixed, and the old
/// texture is now kept alive until the end of the frame, in `vendor/miniquad` (see
/// `vendor/README.md`). This cache stays as the cheap first line of defence.
#[derive(Default)]
pub struct GlyphCache {
    /// Cached characters per raster size (physical pixels, as macroquad keys them).
    seen: RefCell<HashMap<u16, GlyphSet>>,
}

#[derive(Default)]
struct GlyphSet {
    /// U+0000..U+05FF (Latin, Latin Extended, Cyrillic) as a bitmap; the rest in a set.
    low: [u64; 24],
    other: HashSet<char>,
}

impl GlyphSet {
    fn has(&self, c: char) -> bool {
        let u = c as usize;
        if u < 24 * 64 {
            self.low[u / 64] & (1 << (u % 64)) != 0
        } else {
            self.other.contains(&c)
        }
    }

    fn add(&mut self, c: char) {
        let u = c as usize;
        if u < 24 * 64 {
            self.low[u / 64] |= 1 << (u % 64);
        } else {
            self.other.insert(c);
        }
    }
}

impl GlyphCache {
    /// Make sure every glyph of `text` at `font_size` (the value passed to `draw_text_ex` /
    /// `measure_text`) is in `font`'s atlas before it is used.
    pub fn prepare(&self, font: &Font, text: &str, font_size: u16) {
        let phys = (font_size as f32 * miniquad::window::dpi_scale()).ceil() as u16;
        let mut seen = self.seen.borrow_mut();
        let set = seen.entry(phys).or_default();
        let mut missing: Vec<char> = Vec::new();
        for c in text.chars() {
            if !set.has(c) && !missing.contains(&c) {
                missing.push(c);
            }
        }
        if missing.is_empty() {
            return;
        }
        // draw what's batched with the current atlas texture before it may be replaced
        push_camera_state();
        pop_camera_state();
        crate::profile::count(crate::profile::Counter::Glyphs, missing.len() as u64);
        crate::profile::count(crate::profile::Counter::GlyphFlushes, 1);
        font.populate_font_cache(&missing, phys);
        for c in missing {
            set.add(c);
        }
    }
}

/// Font weight (static Inter files).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    Regular,
    Medium,
    SemiBold,
    Bold,
}

/// Horizontal alignment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// How a run of text looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    /// Size in points.
    pub size: f32,
    pub weight: Weight,
    pub color: Color,
    /// Digits get the fixed advance of "0" (clocks, money, tables).
    pub tabular: bool,
    /// Extra letter spacing in points.
    pub tracking: f32,
    /// Line height as a multiple of `size`.
    pub line_height: f32,
    /// The player's text size (Settings → Text size, 1.0–1.3) baked in by the theme's
    /// type scale: glyphs and line boxes are `size × scale` points. A style made with
    /// [`TextStyle::new`] stays at 1.0; `.size(n)` keeps the scale (a theme style resized
    /// to 11 pt still follows the player's text size).
    pub scale: f32,
}

impl TextStyle {
    pub const fn new(size: f32, weight: Weight, color: Color) -> Self {
        TextStyle {
            size,
            weight,
            color,
            tabular: false,
            tracking: 0.0,
            line_height: 1.4,
            scale: 1.0,
        }
    }
    /// The text-size factor (see [`TextStyle::scale`]).
    pub const fn scaled(mut self, k: f32) -> Self {
        self.scale = k;
        self
    }
    /// The size glyphs are drawn at, in points (`size × scale`).
    pub fn pt(&self) -> f32 {
        self.size * self.scale
    }
    pub const fn color(mut self, c: Color) -> Self {
        self.color = c;
        self
    }
    pub const fn size(mut self, s: f32) -> Self {
        self.size = s;
        self
    }
    pub const fn weight(mut self, w: Weight) -> Self {
        self.weight = w;
        self
    }
    pub const fn tabular(mut self) -> Self {
        self.tabular = true;
        self
    }
    pub const fn tracking(mut self, t: f32) -> Self {
        self.tracking = t;
        self
    }
    pub const fn line_height(mut self, lh: f32) -> Self {
        self.line_height = lh;
        self
    }
    /// Line box height in points.
    pub fn line_h(&self) -> f32 {
        (self.pt() * self.line_height).round()
    }
}

/// The four Inter faces plus measurement caches.
pub struct Fonts {
    faces: [Font; 4],
    scale: Cell<f32>,
    advances: RefCell<HashMap<(Weight, u16, char), f32>>,
    caps: RefCell<HashMap<(Weight, u16), f32>>,
    glyphs: [GlyphCache; 4],
    widths: RefCell<WidthCache>,
}

/// Widths of whole strings already measured (see [`Fonts::measure`]): a label is measured
/// several times a frame (fit, ellipsize, align, draw) and again every frame; macroquad
/// walks it glyph by glyph each time (two hash lookups and two mutex locks per glyph).
/// Keyed by the exact string, weight and raster size; emptied when the DPI changes or it
/// grows past [`WidthCache::MAX`] (clocks and counters make new strings all night).
#[derive(Default)]
struct WidthCache {
    dpi: f32,
    len: usize,
    by_raster: HashMap<(Weight, u16, u32), HashMap<String, f32>>,
}

impl WidthCache {
    const MAX: usize = 8192;

    fn get(&mut self, dpi: f32, key: (Weight, u16, u32), text: &str) -> Option<f32> {
        if self.dpi != dpi {
            self.by_raster.clear();
            self.len = 0;
            self.dpi = dpi;
            return None;
        }
        self.by_raster.get(&key)?.get(text).copied()
    }

    fn put(&mut self, key: (Weight, u16, u32), text: &str, w: f32) {
        if self.len >= Self::MAX {
            self.by_raster.clear();
            self.len = 0;
        }
        self.by_raster
            .entry(key)
            .or_default()
            .insert(text.to_string(), w);
        self.len += 1;
    }
}

impl Fonts {
    /// Load `assets/fonts/Inter-{Regular,Medium,SemiBold,Bold}.ttf`.
    pub async fn load() -> Result<Fonts, macroquad::Error> {
        Fonts::load_from("assets/fonts").await
    }

    pub async fn load_from(dir: &str) -> Result<Fonts, macroquad::Error> {
        let mut faces = Vec::with_capacity(4);
        for name in ["Regular", "Medium", "SemiBold", "Bold"] {
            let mut f = load_ttf_font(&format!("{dir}/Inter-{name}.ttf")).await?;
            f.set_filter(FilterMode::Linear);
            faces.push(f);
        }
        let faces: [Font; 4] = faces.try_into().expect("four faces");
        Ok(Fonts {
            faces,
            scale: Cell::new(1.0),
            advances: RefCell::new(HashMap::new()),
            caps: RefCell::new(HashMap::new()),
            glyphs: Default::default(),
            widths: Default::default(),
        })
    }

    /// The raw macroquad font of a weight.
    pub fn face(&self, w: Weight) -> &Font {
        &self.faces[w as usize]
    }

    /// Set by `Ui::begin_frame` (user `ui_scale`; DPI is handled by macroquad).
    pub fn set_scale(&self, s: f32) {
        self.scale.set(s);
    }

    fn raster(&self, pt: f32) -> (u16, f32) {
        let fs = (pt * self.scale.get()).round().max(1.0);
        (fs as u16, pt / fs)
    }

    fn advance_unit(&self, w: Weight, fs: u16, c: char) -> f32 {
        if let Some(a) = self.advances.borrow().get(&(w, fs, c)) {
            return *a;
        }
        let mut buf = [0u8; 4];
        let s = c.encode_utf8(&mut buf);
        self.prepare(w, fs, s);
        let a = measure_text(s, Some(self.face(w)), fs, 1.0).width;
        self.advances.borrow_mut().insert((w, fs, c), a);
        a
    }

    /// Advance of one character (points).
    pub fn advance(&self, c: char, style: &TextStyle) -> f32 {
        let (fs, k) = self.raster(style.pt());
        self.advance_unit(style.weight, fs, c) * k
    }

    /// Height of capital letters above the baseline (points).
    pub fn cap_height(&self, style: &TextStyle) -> f32 {
        let (fs, k) = self.raster(style.pt());
        let key = (style.weight, fs);
        if let Some(c) = self.caps.borrow().get(&key) {
            return *c * k;
        }
        self.prepare(style.weight, fs, "H");
        let c = measure_text("H", Some(self.face(style.weight)), fs, 1.0).offset_y;
        self.caps.borrow_mut().insert(key, c);
        c * k
    }

    /// See [`GlyphCache`]: new glyphs are cached before a measure / draw, never inside one.
    fn prepare(&self, w: Weight, fs: u16, text: &str) {
        self.glyphs[w as usize].prepare(self.face(w), text, fs);
    }

    fn per_char(style: &TextStyle) -> bool {
        style.tabular || style.tracking != 0.0
    }

    /// Width of a single line (points).
    pub fn measure(&self, text: &str, style: &TextStyle) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        if Self::per_char(style) {
            let digit = self.advance('0', style);
            let n = text.chars().count() as f32;
            return text
                .chars()
                .map(|c| {
                    if style.tabular && c.is_ascii_digit() {
                        digit
                    } else {
                        self.advance(c, style)
                    }
                })
                .sum::<f32>()
                + style.tracking * (n - 1.0).max(0.0);
        }
        let (fs, k) = self.raster(style.pt());
        let dpi = miniquad::window::dpi_scale();
        let key = (style.weight, fs, k.to_bits());
        if let Some(w) = self.widths.borrow_mut().get(dpi, key, text) {
            return w;
        }
        self.prepare(style.weight, fs, text);
        let w = measure_text(text, Some(self.face(style.weight)), fs, k).width;
        self.widths.borrow_mut().put(key, text, w);
        w
    }

    /// Draw one line with its baseline at `y`. Returns the width.
    pub fn draw(&self, text: &str, x: f32, y: f32, style: &TextStyle) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let (fs, k) = self.raster(style.pt());
        self.prepare(style.weight, fs, text);
        let color = faded(style.color);
        let font = self.face(style.weight);
        let (x0, y) = (snap(x), snap(y));
        let params = TextParams {
            font: Some(font),
            font_size: fs,
            font_scale: k,
            color,
            ..Default::default()
        };
        if !Self::per_char(style) {
            draw_text_ex(text, x0, y, params);
            return self.measure(text, style);
        }
        let digit = self.advance('0', style);
        let mut cx = x0;
        let mut buf = [0u8; 4];
        for c in text.chars() {
            let adv = self.advance(c, style);
            let s = c.encode_utf8(&mut buf);
            if style.tabular && c.is_ascii_digit() {
                draw_text_ex(s, snap(cx + (digit - adv) * 0.5), y, params.clone());
                cx += digit;
            } else {
                if c != ' ' {
                    draw_text_ex(s, snap(cx), y, params.clone());
                }
                cx += adv;
            }
            cx += style.tracking;
        }
        cx - x0 - style.tracking
    }

    /// Baseline that vertically centres capitals inside `r`.
    pub fn baseline_in(&self, r: Rect, style: &TextStyle) -> f32 {
        r.y + (r.h + self.cap_height(style)) * 0.5
    }

    /// Single line inside `r`: vertically centred, aligned, ellipsised to fit.
    /// Returns the drawn width.
    /// A text a little too wide first gets up to 15 % smaller (never below 9 pt); only then
    /// is it cut with "…" (long words in cs/uk/ru at a large UI scale).
    /// With a larger text size ([`TextStyle::scale`]) a text that doesn't fit first gives up
    /// the extra size, down to the same floor as at 100 % — larger where it fits, never cut
    /// sooner than at the default size.
    pub fn draw_in(&self, text: &str, r: Rect, style: &TextStyle, align: Align) -> f32 {
        if r.w > 1.0 && self.measure(text, style) > r.w {
            let min = (style.size * 0.85).max(9.0).min(style.pt());
            let mut pt = style.pt();
            while pt > min {
                pt = (pt - 0.5).max(min);
                let st = at_pt(style, pt);
                if self.measure(text, &st) <= r.w {
                    return self.draw_in_exact(text, r, &st, align);
                }
            }
            return self.draw_in_exact(text, r, &at_pt(style, min), align);
        }
        self.draw_in_exact(text, r, style, align)
    }

    /// [`Fonts::draw_in`] at exactly `style.size` (cut with "…" if it doesn't fit).
    fn draw_in_exact(&self, text: &str, r: Rect, style: &TextStyle, align: Align) -> f32 {
        let t = self.ellipsize(text, r.w, style);
        let w = self.measure(&t, style);
        let x = match align {
            Align::Left => r.x,
            Align::Center => r.x + (r.w - w) * 0.5,
            Align::Right => r.x + r.w - w,
        };
        self.draw(&t, x, self.baseline_in(r, style), style)
    }

    /// Like [`Fonts::draw_in`], but a text that doesn't fit first gets smaller (down to
    /// `min_scale` of its size), then — if `r` is tall enough — wraps onto two lines at that
    /// size; only then is it cut with "…". For labels whose words matter (instructions,
    /// names, the ticker) in the longer languages and at a large UI scale.
    pub fn draw_fit(&self, text: &str, r: Rect, style: &TextStyle, align: Align, min_scale: f32) {
        if self.measure(text, style) <= r.w {
            self.draw_in_exact(text, r, style, align);
            return;
        }
        // (the floor is relative to the size at 100 % text, see `draw_in`)
        let min = (style.size * min_scale.clamp(0.5, 1.0))
            .max(9.0)
            .min(style.pt());
        let mut pt = style.pt();
        while pt > min {
            pt = (pt - 0.5).max(min);
            let st = at_pt(style, pt);
            if self.measure(text, &st) <= r.w {
                self.draw_in_exact(text, r, &st, align);
                return;
            }
        }
        let st = at_pt(style, min);
        let lh = st.line_h();
        if r.h >= lh * 2.0 - 1.0 {
            let lines = self.wrap(text, r.w, &st);
            if lines.len() >= 2 {
                let top = r.y + (r.h - lh * 2.0) * 0.5;
                let n = lines.len().min(2);
                let mut shown: Vec<String> = lines[..n].to_vec();
                if lines.len() > 2 {
                    let rest = lines[1..].join(" ");
                    shown[1] = self.ellipsize(&rest, r.w, &st).into_owned();
                }
                for (i, l) in shown.iter().enumerate() {
                    self.draw_in_exact(l, Rect::new(r.x, top + i as f32 * lh, r.w, lh), &st, align);
                }
                return;
            }
        }
        self.draw_in_exact(text, r, &st, align);
    }

    /// Draw so the text ends at `right` (baseline `y`).
    pub fn draw_right(&self, text: &str, right: f32, y: f32, style: &TextStyle) -> f32 {
        let w = self.measure(text, style);
        self.draw(text, right - w, y, style)
    }

    /// Draw centred on `cx` (baseline `y`).
    pub fn draw_centered(&self, text: &str, cx: f32, y: f32, style: &TextStyle) -> f32 {
        let w = self.measure(text, style);
        self.draw(text, cx - w * 0.5, y, style)
    }

    /// Cut with "…" so it fits `max_w`.
    pub fn ellipsize<'a>(&self, text: &'a str, max_w: f32, style: &TextStyle) -> Cow<'a, str> {
        let out = ellipsize_with(text, max_w, |s| self.measure(s, style));
        if matches!(out, Cow::Owned(_)) {
            note_cut(text);
        }
        out
    }

    /// Like [`Fonts::ellipsize`], but the cut falls between words ("No sugar, no…", never
    /// "No su…") unless a single word is wider than the room.
    pub fn ellipsize_words<'a>(
        &self,
        text: &'a str,
        max_w: f32,
        style: &TextStyle,
    ) -> Cow<'a, str> {
        let out = ellipsize_words_with(text, max_w, |s| self.measure(s, style));
        if matches!(out, Cow::Owned(_)) {
            note_cut(text);
        }
        out
    }

    /// Greedy word-wrap into lines no wider than `max_w`.
    pub fn wrap(&self, text: &str, max_w: f32, style: &TextStyle) -> Vec<String> {
        wrap_with(text, max_w, |s| self.measure(s, style))
    }

    /// Wrapped paragraph starting at the top of `r`. At most `max_lines`
    /// (the last one ellipsised). Returns the used height.
    pub fn draw_wrapped(
        &self,
        text: &str,
        r: Rect,
        style: &TextStyle,
        align: Align,
        max_lines: Option<usize>,
    ) -> f32 {
        let lines = self.wrap(text, r.w, style);
        self.draw_lines(&lines, r, style, align, max_lines, usize::MAX)
    }

    /// `style` shrunk like [`Fonts::draw_in`] does (a larger text size first, then down to
    /// 85 %) until `text` is at most `w` wide — for code that draws at a baseline and then
    /// ellipsizes itself.
    pub fn fit_width(&self, text: &str, w: f32, style: &TextStyle) -> TextStyle {
        let min = (style.size * 0.85).max(9.0).min(style.pt());
        let mut st = *style;
        while self.measure(text, &st) > w && st.pt() > min {
            st = at_pt(&st, (st.pt() - 0.5).max(min));
        }
        st
    }

    /// `style`, made a little smaller if needed (first giving up a larger text size, then
    /// down to 85 % of the size) so `text` wraps into at most `max_lines` lines that fit in
    /// `r` — for paragraphs in fixed boxes (cards) at a large text size.
    pub fn fit_lines(&self, text: &str, r: Rect, style: &TextStyle, max_lines: usize) -> TextStyle {
        let ok = |st: &TextStyle| {
            let n = self.wrap(text, r.w, st).len();
            n <= max_lines && n as f32 * st.line_h() <= r.h + 1.0
        };
        let min = (style.size * 0.85).max(9.0).min(style.pt());
        let mut st = *style;
        while !ok(&st) && st.pt() > min {
            st = at_pt(&st, (st.pt() - 0.5).max(min));
        }
        st
    }

    /// Height a wrapped paragraph would take.
    pub fn wrapped_height(
        &self,
        text: &str,
        w: f32,
        style: &TextStyle,
        max_lines: Option<usize>,
    ) -> f32 {
        let n = self.wrap(text, w, style).len();
        let n = max_lines.map_or(n, |m| n.min(m));
        n as f32 * style.line_h()
    }

    /// Draw pre-wrapped lines, revealing only the first `visible_chars`
    /// characters (typewriter). Returns the used height.
    pub fn draw_lines(
        &self,
        lines: &[String],
        r: Rect,
        style: &TextStyle,
        align: Align,
        max_lines: Option<usize>,
        visible_chars: usize,
    ) -> f32 {
        let lh = style.line_h();
        if r.h > 0.5 {
            let n = max_lines.map_or(lines.len(), |m| lines.len().min(m));
            if n as f32 * lh > r.h + lh * 0.5 {
                note_overflow(r, "text taller than its box");
            }
        }
        let cap = self.cap_height(style);
        let count = max_lines.map_or(lines.len(), |m| lines.len().min(m));
        let mut left = visible_chars;
        for (i, line) in lines.iter().take(count).enumerate() {
            let base = r.y + i as f32 * lh + (lh + cap) * 0.5;
            let truncated = i + 1 == count && count < lines.len();
            let full: Cow<str> = if truncated {
                Cow::Owned(format!("{}…", line.trim_end()))
            } else {
                Cow::Borrowed(line.as_str())
            };
            let full: Cow<str> = if self.measure(&full, style) > r.w + 0.5 {
                Cow::Owned(self.ellipsize(&full, r.w, style).into_owned())
            } else {
                full
            };
            let n = full.chars().count();
            let shown: Cow<str> = if left >= n {
                full.clone()
            } else {
                Cow::Owned(full.chars().take(left).collect())
            };
            left = left.saturating_sub(n + 1);
            // alignment uses the full line so revealed text does not slide
            let w = self.measure(&full, style);
            let x = match align {
                Align::Left => r.x,
                Align::Center => r.x + (r.w - w) * 0.5,
                Align::Right => r.x + r.w - w,
            };
            self.draw(&shown, x, base, style);
            if left == 0 && shown.len() < full.len() {
                break;
            }
        }
        count as f32 * lh
    }
}

thread_local! {
    static TEXT_SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

/// The player's text size (1.0–1.3) for layout code that has no `Ui` at hand (row heights
/// computed ahead of drawing). Set by [`crate::ui::Ui::set_text_scale`].
pub fn text_scale() -> f32 {
    TEXT_SCALE.with(|c| c.get())
}

pub(crate) fn set_text_scale_global(s: f32) {
    TEXT_SCALE.with(|c| c.set(s));
}

/// `style` drawn at `pt` points (its text-size factor adjusted, the nominal size kept).
fn at_pt(style: &TextStyle, pt: f32) -> TextStyle {
    if style.size > 0.0 {
        style.scaled(pt / style.size)
    } else {
        *style
    }
}

/// Total characters in wrapped lines, counting one per line break (typewriter length).
pub fn reveal_len(lines: &[String]) -> usize {
    lines
        .iter()
        .map(|l| l.chars().count() + 1)
        .sum::<usize>()
        .saturating_sub(1)
}

/// Greedy word wrap with an injected measure function (testable without fonts).
/// Explicit `\n` start new lines; words longer than the width are broken.
pub fn wrap_with(text: &str, max_w: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in glue_single_letters(para) {
            let word = word.as_str();
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if measure(&candidate) <= max_w {
                line = candidate;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            if measure(word) <= max_w {
                line = word.to_string();
                continue;
            }
            // break a long word by characters
            let mut piece = String::new();
            for c in word.chars() {
                piece.push(c);
                if measure(&piece) > max_w && piece.chars().count() > 1 {
                    piece.pop();
                    out.push(std::mem::take(&mut piece));
                    piece.push(c);
                }
            }
            line = piece;
        }
        out.push(line);
    }
    out
}

/// Split into words, binding one-letter words to the next one with a no-break space
/// (Czech/Ukrainian/Russian typography: "u okna", "v mlze", "і ми" never end a line).
fn glue_single_letters(para: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut pending = String::new();
    for w in para.split(' ').filter(|w| !w.is_empty()) {
        let single = w.chars().count() == 1 && w.chars().all(char::is_alphabetic);
        if !pending.is_empty() {
            pending.push('\u{a0}');
        }
        pending.push_str(w);
        if !single {
            out.push(std::mem::take(&mut pending));
        }
    }
    if !pending.is_empty() {
        out.push(pending);
    }
    out
}

/// Shorten `text` with a trailing "…" so `measure` ≤ `max_w`.
pub fn ellipsize_with<'a>(
    text: &'a str,
    max_w: f32,
    measure: impl Fn(&str) -> f32,
) -> Cow<'a, str> {
    if measure(text) <= max_w + 0.01 {
        return Cow::Borrowed(text);
    }
    // bounds[k] = byte index after the first k chars
    let mut bounds: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    bounds.push(text.len());
    let n = bounds.len() - 1;
    let fits = |k: usize| measure(&format!("{}…", text[..bounds[k]].trim_end())) <= max_w;
    if !fits(0) {
        return Cow::Borrowed("");
    }
    // largest k < n whose prefix + "…" fits (monotonic)
    let (mut lo, mut hi) = (0usize, n.saturating_sub(1));
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        return Cow::Borrowed("…");
    }
    Cow::Owned(format!("{}…", text[..bounds[lo]].trim_end()))
}

/// [`ellipsize_with`], the cut moved back to the last space (and any "·" / "," before it)
/// when there is one: the line ends after a whole word.
pub fn ellipsize_words_with<'a>(
    text: &'a str,
    max_w: f32,
    measure: impl Fn(&str) -> f32,
) -> Cow<'a, str> {
    let cut = ellipsize_with(text, max_w, &measure);
    let Cow::Owned(c) = &cut else {
        return cut;
    };
    let kept = c.trim_end_matches('…');
    // the cut fell right at a word's end, or inside a word: back to the last space
    let head = if text[kept.len()..].starts_with(char::is_whitespace) {
        kept
    } else {
        match kept.rfind(char::is_whitespace) {
            Some(i) => &kept[..i],
            None => return cut,
        }
    };
    // no separator left hanging before the "…" ("Hana ·…")
    let head = head.trim_end_matches([' ', '\u{a0}', '·', ',', ';', ':', '.', '—', '-']);
    if head.is_empty() || head == kept {
        cut
    } else {
        Cow::Owned(format!("{head}…"))
    }
}

/// Up to two initials, uppercase ("Lída Nováková" → "LN", "їжак" → "Ї").
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let mut out = String::new();
    let pick = match words.len() {
        0 => return out,
        1 => vec![words[0]],
        n => vec![words[0], words[n - 1]],
    };
    for w in pick {
        if let Some(c) = w.chars().find(|c| c.is_alphanumeric()) {
            out.extend(c.to_uppercase());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fake monospace font: every char is 10 wide.
    fn mono(s: &str) -> f32 {
        s.chars().count() as f32 * 10.0
    }

    #[test]
    fn glyph_set_tracks_latin_cyrillic_and_the_rest() {
        let mut g = GlyphSet::default();
        for c in ['a', 'ž', 'Щ', 'ї', '€', '🙂'] {
            assert!(!g.has(c));
            g.add(c);
            assert!(g.has(c));
        }
        assert!(!g.has('b') && !g.has('Ш') && !g.has('₽'));
    }

    #[test]
    fn wraps_on_words() {
        let lines = wrap_with("Příliš žluťoučký kůň úpěl", 100.0, mono);
        assert_eq!(lines, vec!["Příliš", "žluťoučký", "kůň úpěl"]);
        for l in &lines {
            assert!(mono(l) <= 100.0);
        }
    }

    #[test]
    fn wraps_newlines_and_long_words() {
        let lines = wrap_with("ab\n\nabcdefghijkl", 50.0, mono);
        assert_eq!(lines, vec!["ab", "", "abcde", "fghij", "kl"]);
    }

    #[test]
    fn wrap_keeps_text() {
        let s = "Їжак ґречно їсть яблуко біля вокзалу";
        let joined = wrap_with(s, 80.0, mono).join(" ").replace('\u{a0}', " ");
        assert_eq!(joined, s);
    }

    #[test]
    fn one_letter_words_stick_to_the_next() {
        // "u" must not stay at the end of a line
        let lines = wrap_with("kdo zastoupí u pokladny", 140.0, mono);
        assert_eq!(lines, vec!["kdo zastoupí", "u\u{a0}pokladny"]);
        assert_eq!(wrap_with("a", 100.0, mono), vec!["a"]);
    }

    #[test]
    fn ellipsis_fits() {
        assert_eq!(ellipsize_with("short", 100.0, mono), "short");
        let e = ellipsize_with("Ďakujem, ľúbim ťa", 80.0, mono);
        assert!(mono(&e) <= 80.0);
        assert!(e.ends_with('…'));
        assert!(e.starts_with("Ďakujem"));
        assert_eq!(ellipsize_with("abc", 5.0, mono), "");
        assert_eq!(ellipsize_with("abc", 12.0, mono), "…");
    }

    /// QA 2026-12-17: the mini-game card's wish line was cut mid-word ("No su…").
    #[test]
    fn a_word_ellipsis_ends_after_a_whole_word() {
        let line = "Passenger · Bitter. Like my mood. No sugar.";
        let e = ellipsize_words_with(line, 360.0, mono);
        assert_eq!(e, "Passenger · Bitter. Like my mood…");
        assert!(mono(&e) <= 360.0);
        assert_eq!(
            ellipsize_words_with("Hana · Something", 80.0, mono),
            "Hana…"
        );
        // cut right at a word's end: kept as it is
        assert_eq!(ellipsize_words_with("ab cd ef", 60.0, mono), "ab cd…");
        // a "·" left hanging goes with the cut word
        assert_eq!(
            ellipsize_words_with("Hana · Something warm", 110.0, mono),
            "Hana…"
        );
        // one long word: cut inside it as before
        assert_eq!(
            ellipsize_words_with("Supercalifragilistic", 60.0, mono),
            "Super…"
        );
        assert_eq!(ellipsize_words_with("short", 100.0, mono), "short");
    }

    #[test]
    fn text_size_scales_the_theme_type_scale_only() {
        let mut t = crate::ui::Theme::SHIFTELLA;
        let body = t.body();
        assert_eq!((body.pt(), body.line_h()), (13.0, 18.0));
        t.text_scale = 1.3;
        let big = t.body();
        assert_eq!(big.size, 13.0, "the nominal size stays");
        assert!((big.pt() - 16.9).abs() < 1e-4);
        assert_eq!(
            big.line_h(),
            (16.9_f32 * 1.4).round(),
            "line boxes grow with it"
        );
        // a theme style resized keeps the player's text size
        assert!((t.small().size(10.0).pt() - 13.0).abs() < 1e-4);
        // the logo and hand-made styles don't
        assert_eq!(t.display().pt(), 44.0);
        assert_eq!(TextStyle::new(9.0, Weight::Bold, WHITE).pt(), 9.0);
    }

    #[test]
    fn reveal_counts_breaks() {
        let lines = vec!["ab".to_string(), "cde".to_string()];
        assert_eq!(reveal_len(&lines), 6);
    }

    #[test]
    fn initials_unicode() {
        assert_eq!(initials("Lída Nováková"), "LN");
        assert_eq!(initials("čeněk"), "Č");
        assert_eq!(initials("  їжак  ґречний "), "ЇҐ");
        assert_eq!(initials(""), "");
        assert_eq!(initials("Jan Petr Svoboda"), "JS");
    }
}

thread_local! {
    static OVERFLOWS: std::cell::RefCell<Vec<(Rect, String)>> = const { std::cell::RefCell::new(Vec::new()) };
    static CUTS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Layout debug: a text cut with "…" to fit (logged once by `Ui::end_frame`, so a sweep can
/// list every truncated string per language and resolution).
fn note_cut(text: &str) {
    if !LAYOUT_DEBUG.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    CUTS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() < 256 {
            c.push(text.to_string());
        }
    });
}

/// Texts cut with "…" this frame (see [`note_cut`]).
pub(crate) fn take_cuts() -> Vec<String> {
    CUTS.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

/// Set by `Ui::new` from `SHIFTELLA_LAYOUT_DEBUG`.
pub(crate) static LAYOUT_DEBUG: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Layout debug: remember a text box whose text doesn't fit (drawn by `Ui::end_frame`).
fn note_overflow(r: Rect, what: &str) {
    if !LAYOUT_DEBUG.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    OVERFLOWS.with(|o| {
        let mut o = o.borrow_mut();
        if o.len() < 256 {
            o.push((r, what.to_string()));
        }
    });
}

/// Text boxes that overflowed this frame (see [`note_overflow`]).
pub(crate) fn take_overflows() -> Vec<(Rect, String)> {
    OVERFLOWS.with(|o| std::mem::take(&mut *o.borrow_mut()))
}
