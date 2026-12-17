//! A lightweight per-frame profiler: `SHIFTELLA_PROFILE=path.csv` writes one CSV row per
//! frame with the CPU time of the frame's parts and a few counters (glyphs rasterised,
//! static layer rebuilds, light map / render target creations, face bakes, snapshots).
//!
//! Off (the default) every call is one relaxed atomic load and nothing else: no clock reads,
//! no allocation. The game binary's allocator ([`CountingAlloc`]) counts the main thread's
//! heap allocations per frame while profiling (one relaxed load per allocation when off). `tools/profile_summary.py path.csv` prints medians / p95 / p99 per part.
//!
//! Times are the main thread's **CPU** time (`CLOCK_THREAD_CPUTIME_ID`), not wall time, so
//! other processes loading the machine don't show up as "slow frames"; `frame_wall` and
//! `present_wall` (the `next_frame().await`: GL flush of the batched draw calls + swap) are
//! wall time.
//!
//! Sections nest: `world` contains `lighting`, `ui` contains `photos`; `frame` is everything
//! from the top of the loop to `next_frame()`.
//!
//! Finer: `SHIFTELLA_PROFILE_MARKS=1` makes every [`mark`] flush the GL batch and print a
//! per-mark table (CPU ms, vertices, draw calls, allocations a frame) at exit — the flushes
//! cost draw calls, so read frame times from a run without it. For an exact framebuffer
//! size on a Retina Mac: `SHIFTELLA_HIGH_DPI=0 SHIFTELLA_WINDOW=1280x720` (1280×720 px) or
//! `SHIFTELLA_WINDOW=960x540` (1920×1080 px at 2×). Compare screenshots with
//! `cargo run --release --example png_diff -- a.png b.png [diff.png]`.

use std::cell::RefCell;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

static ON: AtomicBool = AtomicBool::new(false);

/// A timed part of the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Sec {
    /// The whole frame (top of the loop → before `next_frame()`).
    Frame,
    /// Face bakes for avatars (`register_faces` & co).
    Faces,
    /// Cutscene player, events, the sim ticks.
    Sim,
    /// Hands-on loop, autoplayer, autosave, audio decisions.
    Hands,
    /// `WorldScene::update` + `refresh` (people views, tracks, emotes).
    Refresh,
    /// The world draw (street, statics, furniture queue, people, lighting, emotes).
    World,
    /// The light map (inside `world`).
    Lighting,
    /// Overlays drawn over the world (hands view, build overlay, stories).
    Overlay,
    /// HUD, panels, overlays, toasts.
    Ui,
    /// Polaroid snapshots rendered for the journal (inside `ui`).
    Photos,
    /// The walk home / back step screen (instead of world + ui).
    Walk,
    /// `next_frame().await` (wall time: flush + swap).
    Present,
}

const SECS: [(&str, Sec); 12] = [
    ("frame", Sec::Frame),
    ("faces", Sec::Faces),
    ("sim", Sec::Sim),
    ("hands", Sec::Hands),
    ("refresh", Sec::Refresh),
    ("world", Sec::World),
    ("lighting", Sec::Lighting),
    ("overlay", Sec::Overlay),
    ("ui", Sec::Ui),
    ("photos", Sec::Photos),
    ("walk", Sec::Walk),
    ("present", Sec::Present),
];

/// Things counted per frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Counter {
    /// Characters newly rasterised into a font atlas.
    Glyphs,
    /// `GlyphCache::prepare` calls that had to rasterise (each flushes the batch).
    GlyphFlushes,
    /// Static layer (floors, walls) rebuilds.
    Statics,
    /// Render targets created (light map, static layer, faces, photos).
    RenderTargets,
    /// Faces baked.
    FaceBakes,
    /// Polaroid snapshots rendered.
    PhotoRenders,
    /// Sim ticks.
    Ticks,
    /// GL draw calls (from the vendored miniquad's counters).
    DrawCalls,
    /// GL buffer uploads (`glBufferSubData`; two per macroquad batch).
    BufferUpdates,
    /// Kilobytes of vertex + index data uploaded.
    UploadKb,
    /// Vertices uploaded (all of them).
    Vertices,
    /// Vertices of the UI's own meshes (`ui::draw`: glass, rounded rects, strokes, icons).
    UiVerts,
    /// Vertices of the world's mesh brushes (`render::draw`: fans, radial gradients, quads).
    BrushVerts,
    /// Real texture binds (`glBindTexture` past miniquad's binding cache).
    TexBinds,
    /// Clears of the screen or a render target (light map, static layer, faces, photos):
    /// each one a full pass over its pixels (a fill-rate hint).
    Clears,
    /// Heap allocations on the main thread (binary only: [`CountingAlloc`]).
    Allocs,
    /// Kilobytes allocated on the main thread.
    AllocKb,
}

const COUNTERS: [&str; 17] = [
    "glyphs",
    "glyph_flushes",
    "statics",
    "render_targets",
    "face_bakes",
    "photo_renders",
    "ticks",
    "draw_calls",
    "buffer_updates",
    "upload_kb",
    "vertices",
    "ui_verts",
    "brush_verts",
    "tex_binds",
    "clears",
    "allocs",
    "alloc_kb",
];

struct State {
    out: std::io::BufWriter<std::fs::File>,
    frame: u64,
    started: Instant,
    frame_wall: Instant,
    cpu: [u64; SECS.len()],
    counts: [u64; COUNTERS.len()],
    present_wall_ns: u64,
    /// miniquad's GL counters at the start of this frame.
    gl0: (u64, u64, u64, u64),
    /// miniquad's (texture binds, clears) at the start of this frame.
    binds0: (u64, u64),
    /// The allocator's (count, bytes) at the start of this frame.
    alloc0: (u64, u64),
}

thread_local! {
    /// Set on the thread that profiles (the main thread): only its allocations count.
    static COUNT_ALLOCS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
static ALLOCS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static ALLOC_BYTES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The system allocator, counting the main thread's allocations while profiling
/// (`#[global_allocator]` in the game binary). Off it adds one relaxed load per allocation.
pub struct CountingAlloc;

// SAFETY: every call goes straight to the system allocator; the counting only reads a
// const-initialised thread-local `Cell` (no allocation, no destructor) and bumps atomics.
unsafe impl std::alloc::GlobalAlloc for CountingAlloc {
    #[inline]
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        note_alloc(layout.size());
        unsafe { std::alloc::System.alloc(layout) }
    }
    #[inline]
    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        note_alloc(layout.size());
        unsafe { std::alloc::System.alloc_zeroed(layout) }
    }
    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }
    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, new: usize) -> *mut u8 {
        note_alloc(new);
        unsafe { std::alloc::System.realloc(ptr, layout, new) }
    }
}

#[inline(always)]
fn note_alloc(bytes: usize) {
    if on() && COUNT_ALLOCS.with(|c| c.get()) {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(bytes as u64, Ordering::Relaxed);
    }
}

fn read_allocs() -> (u64, u64) {
    (
        ALLOCS.load(Ordering::Relaxed),
        ALLOC_BYTES.load(Ordering::Relaxed),
    )
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// True while profiling (one relaxed load).
#[inline(always)]
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Starts profiling if `SHIFTELLA_PROFILE` names a file (call once, on the main thread).
pub fn init() {
    let Some(path) = std::env::var("SHIFTELLA_PROFILE")
        .ok()
        .filter(|p| !p.trim().is_empty())
    else {
        return;
    };
    let file = match std::fs::File::create(&path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("warning: SHIFTELLA_PROFILE={path}: {e}");
            return;
        }
    };
    let mut out = std::io::BufWriter::new(file);
    let mut head = String::from("frame,t,scene,frame_wall,present_wall");
    for (name, _) in SECS {
        head.push(',');
        head.push_str(name);
    }
    for c in COUNTERS {
        head.push(',');
        head.push_str(c);
    }
    let _ = writeln!(out, "{head}");
    let now = Instant::now();
    STATE.with(|s| {
        *s.borrow_mut() = Some(State {
            out,
            frame: 0,
            started: now,
            frame_wall: now,
            cpu: [0; SECS.len()],
            counts: [0; COUNTERS.len()],
            present_wall_ns: 0,
            gl0: macroquad::miniquad::stats::read(),
            binds0: macroquad::miniquad::stats::read_binds(),
            alloc0: read_allocs(),
        })
    });
    COUNT_ALLOCS.with(|c| c.set(true));
    marks_init();
    ON.store(true, Ordering::Relaxed);
}

/// This thread's CPU time in nanoseconds (0 where unsupported).
fn thread_cpu_ns() -> u64 {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn clock_gettime_nsec_np(clock_id: u32) -> u64;
        }
        /// `CLOCK_THREAD_CPUTIME_ID` in `<time.h>`.
        const CLOCK_THREAD_CPUTIME_ID: u32 = 16;
        // SAFETY: a plain libc call with a valid clock id.
        unsafe { clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID) }
    }
    #[cfg(not(target_os = "macos"))]
    {
        0
    }
}

/// A running section: its CPU time is added when it is dropped.
pub struct Span {
    start: Option<(Sec, u64, Instant)>,
}

/// Times a section until the returned guard drops (nothing at all when profiling is off).
#[inline]
pub fn span(sec: Sec) -> Span {
    if !on() {
        return Span { start: None };
    }
    Span {
        start: Some((sec, thread_cpu_ns(), Instant::now())),
    }
}

impl Drop for Span {
    fn drop(&mut self) {
        let Some((sec, cpu0, wall0)) = self.start else {
            return;
        };
        let cpu = thread_cpu_ns().saturating_sub(cpu0);
        let wall = wall0.elapsed().as_nanos() as u64;
        STATE.with(|s| {
            if let Some(s) = s.borrow_mut().as_mut() {
                s.cpu[sec as usize] += cpu;
                if sec == Sec::Present {
                    s.present_wall_ns += wall;
                }
            }
        });
    }
}

/// Adds `n` to a counter of this frame.
#[inline]
pub fn count(c: Counter, n: u64) {
    if !on() {
        return;
    }
    STATE.with(|s| {
        if let Some(s) = s.borrow_mut().as_mut() {
            s.counts[c as usize] += n;
        }
    });
}

/// Ends a frame (call right after `next_frame().await`): writes its row and starts the next.
/// `scene` is a short label of what was on screen (no commas).
pub fn frame_end(scene: &str) {
    if !on() {
        return;
    }
    STATE.with(|s| {
        let mut b = s.borrow_mut();
        let Some(s) = b.as_mut() else { return };
        let now = Instant::now();
        let gl = macroquad::miniquad::stats::read();
        s.counts[Counter::BufferUpdates as usize] += gl.0 - s.gl0.0;
        s.counts[Counter::UploadKb as usize] += (gl.1 - s.gl0.1) / 1024;
        s.counts[Counter::DrawCalls as usize] += gl.2 - s.gl0.2;
        s.counts[Counter::Vertices as usize] += gl.3 - s.gl0.3;
        s.gl0 = gl;
        let binds = macroquad::miniquad::stats::read_binds();
        s.counts[Counter::TexBinds as usize] += binds.0 - s.binds0.0;
        s.counts[Counter::Clears as usize] += binds.1 - s.binds0.1;
        s.binds0 = binds;
        let allocs = read_allocs();
        s.counts[Counter::Allocs as usize] += allocs.0 - s.alloc0.0;
        s.counts[Counter::AllocKb as usize] += (allocs.1 - s.alloc0.1) / 1024;
        let ms = |ns: u64| ns as f64 / 1e6;
        let mut row = format!(
            "{},{:.3},{},{:.3},{:.3}",
            s.frame,
            (now - s.started).as_secs_f64(),
            scene.replace(',', ";"),
            (now - s.frame_wall).as_secs_f64() * 1000.0,
            ms(s.present_wall_ns)
        );
        for v in s.cpu {
            row.push_str(&format!(",{:.3}", ms(v)));
        }
        for v in s.counts {
            row.push_str(&format!(",{v}"));
        }
        let _ = writeln!(s.out, "{row}");
        // (the row's own formatting is not the next frame's)
        s.alloc0 = read_allocs();
        if MARKS_ON.load(Ordering::Relaxed) {
            // (the first frame — boot, atlases, static layers — is left out)
            let first = s.frame == 0;
            MARKS.with(|m| {
                let mut m = m.borrow_mut();
                if first {
                    m.totals.clear();
                } else {
                    m.frames += 1;
                }
            });
            marks_frame();
        }
        s.frame += 1;
        s.frame_wall = now;
        s.cpu = [0; SECS.len()];
        s.counts = [0; COUNTERS.len()];
        s.present_wall_ns = 0;
    });
}

static MARKS_ON: AtomicBool = AtomicBool::new(false);

/// One mark's totals: calls, main-thread CPU ns and vertices since the mark before it.
#[derive(Default)]
struct MarkTotal {
    calls: u64,
    cpu_ns: u64,
    verts: u64,
    draw_calls: u64,
    allocs: u64,
}

struct Marks {
    /// (CPU ns, vertices, draw calls, allocations) at the last mark.
    last: (u64, u64, u64, u64),
    totals: Vec<(&'static str, MarkTotal)>,
    frames: u64,
}

thread_local! {
    static MARKS: RefCell<Marks> = const {
        RefCell::new(Marks { last: (0, 0, 0, 0), totals: Vec::new(), frames: 0 })
    };
}

/// `SHIFTELLA_PROFILE_MARKS=1` (with `SHIFTELLA_PROFILE`): [`mark`] flushes the GL batch and
/// credits the CPU time and vertices since the mark before to its label; the totals per
/// frame go to stderr at exit. The flushes add draw calls: use it to find what costs, not to
/// time the frame.
fn marks_init() {
    if std::env::var("SHIFTELLA_PROFILE_MARKS").is_ok_and(|v| v != "0") {
        MARKS_ON.store(true, Ordering::Relaxed);
        marks_frame();
    }
}

/// Credits everything drawn since the previous mark to `label` (see [`marks_init`]); off
/// it is one relaxed load.
#[inline]
pub fn mark(label: &'static str) {
    if !MARKS_ON.load(Ordering::Relaxed) {
        return;
    }
    // SAFETY: the main thread, between draw calls (macroquad's own flush)
    unsafe { macroquad::window::get_internal_gl() }.flush();
    let (_, _, dc, verts) = macroquad::miniquad::stats::read();
    let cpu = thread_cpu_ns();
    MARKS.with(|m| {
        let mut m = m.borrow_mut();
        let (c0, v0, d0, a0) = m.last;
        let allocs = read_allocs().0;
        let i = match m.totals.iter().position(|(l, _)| *l == label) {
            Some(i) => i,
            None => {
                m.totals.push((label, MarkTotal::default()));
                m.totals.len() - 1
            }
        };
        let t = &mut m.totals[i].1;
        t.calls += 1;
        t.cpu_ns += cpu.saturating_sub(c0);
        t.verts += verts.saturating_sub(v0);
        t.draw_calls += dc.saturating_sub(d0);
        t.allocs += allocs.saturating_sub(a0);
        // (the bookkeeping itself is not the next part's)
        m.last = (thread_cpu_ns(), verts, dc, read_allocs().0);
    });
}

/// Starts a frame's marks (the time before it is nobody's).
fn marks_frame() {
    if !MARKS_ON.load(Ordering::Relaxed) {
        return;
    }
    let (_, _, dc, verts) = macroquad::miniquad::stats::read();
    MARKS.with(|m| {
        let mut m = m.borrow_mut();
        m.last = (thread_cpu_ns(), verts, dc, read_allocs().0);
    });
}

/// Flushes the CSV (call before the process exits).
pub fn finish() {
    if !on() {
        return;
    }
    STATE.with(|s| {
        if let Some(s) = s.borrow_mut().as_mut() {
            let _ = s.out.flush();
        }
    });
    if MARKS_ON.load(Ordering::Relaxed) {
        MARKS.with(|m| {
            let m = m.borrow();
            let n = m.frames.max(1) as f64;
            eprintln!("marks per frame ({} frames):", m.frames);
            eprintln!(
                "{:>28} {:>8} {:>9} {:>6} {:>7}",
                "mark", "cpu ms", "verts", "draws", "allocs"
            );
            for (l, t) in &m.totals {
                eprintln!(
                    "{l:>28} {:8.3} {:9.0} {:6.1} {:7.0}",
                    t.cpu_ns as f64 / 1e6 / n,
                    t.verts as f64 / n,
                    t.draw_calls as f64 / n,
                    t.allocs as f64 / n
                );
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_by_default_and_spans_cost_nothing() {
        // the test binary never sets SHIFTELLA_PROFILE for this thread's state
        let s = span(Sec::World);
        assert!(s.start.is_none() || on());
        count(Counter::Glyphs, 3);
        frame_end("test");
    }

    #[test]
    fn thread_cpu_time_moves_forward() {
        let a = thread_cpu_ns();
        let mut x = 0u64;
        for i in 0..2_000_000u64 {
            x = x.wrapping_add(i * i);
        }
        std::hint::black_box(x);
        let b = thread_cpu_ns();
        if cfg!(target_os = "macos") {
            assert!(b > a);
        }
    }
}
