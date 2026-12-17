# Vendored crates

Patches are numbered across all vendored crates (1–12 miniquad, 13–15 quad-snd, 16– macroquad).

## `miniquad` 0.4.11 (patched)

An unmodified copy of `miniquad` 0.4.11 from crates.io (upstream git
`4f13d4a70caf6a8cbf0187a95461658e7812b566`), wired in through `[patch.crates-io]` in
`Cargo.toml`, plus the patches below (every changed line or block is marked
`[shiftella patch]`).

### Why

Black boxes instead of text (mostly the Russian UI, intermittently ~50 % of runs on the main
menu). When a macroquad font atlas runs out of room it doubles: `Atlas::texture()` deletes the
old GL texture and creates a bigger one. miniquad's GL backend keeps a cache of which texture
is bound to each unit, but `delete_texture` did not update it (the `clear_texture_bindings()`
call there is commented out upstream). OpenGL unbinds a deleted texture and usually hands the
same name to the very next `glGenTextures`, so the new atlas texture got the old name, the
cache believed it was already bound and skipped `glBindTexture`, and the upload went to texture
0. The new atlas texture stayed empty/incomplete and every glyph drawn from it was black, every
frame, until the atlas grew again.

### What the patch does

1. `delete_texture` no longer frees a GL texture immediately: it is queued and freed in
   `commit_frame` (end of the frame). Draw calls batched earlier in the same frame — e.g. glyph
   quads of a font whose atlas regrows mid-batch — keep sampling a live texture, and a deleted
   name can't be reused inside the frame.
2. When the queued textures are freed, they are also dropped from the binding cache
   (`GlCache::forget_texture`), so a reused GL name is always really bound.
3. `#[allow(dead_code)]` on an Android-only function, to keep our builds warning-free.
4. **Stream buffers are re-specified on update** (`buffer_update`: `glBufferData` instead of
   `glBufferSubData` for `BufferUsage::Stream`). macroquad uploads two stream buffers per
   draw call every frame; writing into a store the GPU may still read (last frame's batch)
   made Apple's GL-on-Metal copy through a staging buffer and a blit encoder per update —
   ~30 % of the main thread on a busy night. Orphaning gives the driver a fresh store and a
   plain copy (a busy night's main-thread CPU per frame went from ~9.5 to ~6 ms with this
   alone). Same data, same draws, identical pixels.
5. `miniquad::stats` — relaxed atomic counters (buffer updates, bytes, vertices, draw calls,
   texture binds in `GlCache::bind_texture`, clears in `clear`; `read_binds()`) read by the
   game's frame profiler (`SHIFTELLA_PROFILE`, `src/profile.rs`).

### Windows: DPI and fullscreen (`src/native/windows.rs`, `src/lib.rs`)

The game asks for `high_dpi` and its `.exe` manifest declares per-monitor-v2 DPI awareness
(`packaging/windows/shiftella.exe.manifest`). miniquad's Windows backend did not follow it
through. Every changed function / block is marked `[shiftella patch]`:

6. **DPI awareness**: `set_process_dpi_aware` keeps an awareness the manifest already set,
   otherwise asks for per-monitor v2 (`SetProcessDpiAwarenessContext`, then
   `SetProcessDpiAwareness`, then the old `SetProcessDPIAware`). Upstream only called
   `SetProcessDPIAware` (system aware: Windows bitmap-stretches the window — blurry — on a
   monitor whose scale differs from the primary one's at sign-in).
7. **The window's own DPI** (`window_dpi`: `GetDpiForWindow`, else the DPI of the window's
   monitor) instead of the DPI of the monitor at (1, 1).
8. **`Conf::window_width/height` are logical points** (`fit_window`), as on macOS: at 150 %
   a 1280×720 request is a 1920×1080-pixel client area, fitted (same aspect) into the
   monitor's work area and centred. Upstream used them as physical pixels: a small window with
   an oversized, cramped UI at 125–200 % scaling.
9. **The framebuffer is the client area, pixel for pixel** (`update_dimensions`). Upstream went
   client → logical (truncated) → framebuffer and came out a pixel or two short at 125 / 150 %.
10. **`WM_DPICHANGED`** (`dpi_changed`): moving the window to a monitor with another scale, or
    changing the scale in Windows Settings, updates `dpi_scale` and takes the size Windows
    suggests; upstream ignored it.
11. **Fullscreen** (`set_fullscreen`, `cover_monitor`): a borderless window over the monitor
    the window is on; leaving restores the exact windowed placement (`GetWindowPlacement` /
    `SetWindowPlacement`, maximized included). It is a no-op when nothing changes. Upstream
    covered the primary monitor's `SM_CXSCREEN`×`SM_CYSCREEN`, and on the way back — also
    when already windowed, as when the game applies its saved "windowed" setting at startup —
    moved the window to the top-left corner of the screen with the framebuffer size as its
    *outer* size.
12. `miniquad::window::platform_info()` — one line about the DPI set-up (awareness, DPI,
    client size) that the game writes to its log (`shiftella.log`); empty off Windows.

The newer user32 functions are looked up at run time (`user32_proc`), so the executable still
starts on Windows versions without them.

### Updating

When bumping macroquad/miniquad, check whether upstream fixed the binding cache in
`delete_texture` and the Windows DPI / fullscreen handling above; if so drop `vendor/miniquad`
and the `[patch.crates-io]` entry, otherwise re-copy the new version from
`~/.cargo/registry/src/*/miniquad-*` and re-apply this diff and the Windows patch
(`git log -p -- vendor/miniquad/src/native/windows.rs`).

```diff
--- a/src/graphics/gl/cache.rs
+++ b/src/graphics/gl/cache.rs
@@ -108,6 +108,22 @@
         self.bind_texture(slot_index, self.stored_target, self.stored_texture);
     }
 
+    /// [shiftella patch] Forget a deleted texture: GL has already unbound it everywhere.
+    pub fn forget_texture(&mut self, texture: GLuint) {
+        for cached in self.textures.iter_mut() {
+            if cached.texture == texture {
+                *cached = CachedTexture {
+                    target: 0,
+                    texture: 0,
+                };
+            }
+        }
+        if self.stored_texture == texture {
+            self.stored_target = 0;
+            self.stored_texture = 0;
+        }
+    }
+
     pub fn clear_buffer_bindings(&mut self) {
         self.bind_buffer(GL_ARRAY_BUFFER, 0, None);
         self.vertex_buffer = 0;
--- a/src/graphics/gl.rs
+++ b/src/graphics/gl.rs
@@ -519,6 +519,8 @@
     default_framebuffer: GLuint,
     pub(crate) cache: GlCache,
     pub(crate) info: ContextInfo,
+    /// [shiftella patch] GL textures released by `delete_texture`, freed in `commit_frame`.
+    deleted_textures: Vec<GLuint>,
 }
 
 impl Default for GlContext {
@@ -548,6 +550,7 @@
                 buffers: ResourceManager::default(),
                 textures: Textures(vec![]),
                 info,
+                deleted_textures: Vec::new(),
                 cache: GlCache {
                     stored_index_buffer: 0,
                     stored_index_type: None,
@@ -915,9 +918,9 @@
 
         let t = self.textures.get(texture);
         match &t.raw {
-            TextureOrRenderbuffer::Texture(raw) => unsafe {
-                glDeleteTextures(1, raw as *const _);
-            },
+            // [shiftella patch] Freed at the end of the frame: draw calls batched earlier in
+            // this frame may still sample it (e.g. a font atlas that regrew mid-batch).
+            TextureOrRenderbuffer::Texture(raw) => self.deleted_textures.push(*raw),
             TextureOrRenderbuffer::Renderbuffer(raw) => unsafe {
                 glDeleteRenderbuffers(1, raw as *const _);
             },
@@ -1720,6 +1723,14 @@
     fn commit_frame(&mut self) {
         self.cache.clear_buffer_bindings();
         self.cache.clear_texture_bindings();
+        // [shiftella patch] GL unbinds a deleted texture and may hand its name to the next
+        // glGenTextures: drop it from the binding cache too, or that new texture is never
+        // really bound and its upload lands in texture 0 (black boxes after a font atlas
+        // regrows).
+        for raw in std::mem::take(&mut self.deleted_textures) {
+            unsafe { glDeleteTextures(1, &raw as *const _) };
+            self.cache.forget_texture(raw);
+        }
     }
 
     fn draw(&self, base_element: i32, num_elements: i32, num_instances: i32) {
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -99,6 +99,8 @@
 }
 /// This for now is Android specific since the process can continue running but the display
 /// is restarted. We support reinitializing the display.
+// [shiftella patch] silence the upstream dead-code warning on desktop builds
+#[cfg_attr(not(target_os = "android"), allow(dead_code))]
 fn set_or_replace_display(display: native::NativeDisplayData) {
     if let Some(m) = NATIVE_DISPLAY.get() {
         // Replace existing display
```

## `quad-snd` 0.2.8 (patched)

An unmodified copy of `quad-snd` 0.2.8 from crates.io (upstream git
`5043a949ce02bc2119cfb7fb804ebec75ff71447`) — macroquad's audio backend — wired in through
`[patch.crates-io]` in `Cargo.toml`, plus the patches below (every changed function or block is
marked `[shiftella patch]`; numbered 13–15). The game also depends on it directly (same version, so the same
crate) to read the output status.

### Why

No sound device, no game start. On a Windows PC without an audio output device (no speakers,
a disabled sound card, a remote desktop or CI runner) the WASAPI backend's audio thread hit
`assert!(hr >= 0, "GetDefaultAudioEndPoint failed")` right after macroquad created its
context: the panic went into `shiftella.log` as a crash, the thread died with the mixer, and
from then on every sound call failed its channel send and printed "Audio thread died" (to no
console in a release build). On macOS the same kind of asserts sit in `AudioContext::new` on
the **main** thread (a failure there stops the game before its first frame); on Linux the ALSA
thread `panic!`s when no PCM device opens.

### What the patch does

13. **No output device → silent, not a panic** (`wasapi_snd.rs`, `coreaudio_snd.rs`,
    `alsa_snd.rs`). The device setup returns an error instead of asserting (WASAPI: every
    setup call, and the COM objects / event made so far are released; CoreAudio: the queue
    is disposed and the mixer taken back from the callback; ALSA: only "no PCM device
    opens", the rarer failures on an open device still panic as upstream). The mixer then
    runs as a sink on its own thread (`Mixer::discard_messages`): it takes every message and
    drops it, so sends never fail and loaded samples are freed. With a device, sound works
    exactly as before.
14. **`quad_snd::output_status()` / `wait_output_status(timeout)`** (`src/output.rs`):
    `Pending`, `Ready` or `Unavailable(reason)` — set by the three desktop backends once the
    setup has finished. The game waits for it at boot (`audio::check_output_device`), logs
    `warn  audio: no output device, running without sound (<reason>)` once, skips loading
    the sounds, and Settings shows "No audio device found" next to *Sound*.
    `SHIFTELLA_NO_AUDIO_DEVICE=1` makes every backend act as if there were no device (to try
    the silent path on a machine that has one).

15. **A soft limiter on the mixed output** (`quad_snd::soft_clip`, applied at the end of
    `Mixer::fill_audio_buffer`). Upstream only sums the playing sounds; a busy night (many
    one-shots over the music and the rain) could pass full scale and clip hard on the device.
    Samples within ±0.8 are untouched; above, they bend smoothly (the same slope at the knee,
    a `tanh` curve) towards ±1 and never reach it. The game's own mix keeps the usual sum
    well under the knee (`soundscape::Limiter`: voice cap, density, headroom); this is the
    safety net. Tested from the game (`audio::tests::soft_clip_*`).

CI checks it for real: GitHub's Windows runners have no audio device, and the `windows`
workflow runs `examples/audio_probe.rs` (the game's audio set-up and sound calls without a
window — the runner has no OpenGL for the game itself) and fails on a `PANIC` in its log.

### Updating

When bumping macroquad/quad-snd, check whether upstream stopped asserting on a missing
device; if so drop `vendor/quad-snd`, the `[patch.crates-io]` entry and the direct dependency
(and the game's status check), otherwise re-copy the new version from
`~/.cargo/registry/src/*/quad-snd-*` and re-apply `git log -p -- vendor/quad-snd`.

## `macroquad` 0.4.16 (patched)

An unmodified copy of `macroquad` 0.4.16 from crates.io (`src/`, licences, README; the
`Cargo.toml` without its examples and tests), wired in through `[patch.crates-io]`, plus the
patches below (marked `[shiftella patch]`, all in `src/text/atlas.rs`).

### Why

Hitches when new text appears (a toast, a card, the summary, a first Russian letter): every
glyph added to a font atlas marked it dirty, and the next use re-uploaded the **whole** atlas
texture (1024² or 2048² RGBA: 4–16 MB per font face) — 10–15 ms on an M-series Mac, one at
60 ms, a few times a minute; more on integrated graphics. Glyphs were also copied pixel by
pixel through `f32` colours.

### What the patch does

16. **Partial atlas uploads.** `cache_sprite` keeps the rectangle written since the last
    upload; `texture()` uploads only that (`texture_update_part`), a few KB. A regrowth still
    makes a new texture from the whole image (as before).
17. **Row copies** of a glyph into the atlas instead of `get_pixel` / `set_pixel` per pixel
    (the same bytes: the `u8 → f32 → u8` round trip is exact for all 256 values).
18. `[lints.rust]` in its `Cargo.toml` keeps it as quiet as the crates.io build (a path
    dependency's warnings are not capped): its `one_screenshot` cfg, `static_mut_refs`,
    `mismatched_lifetime_syntaxes`.

Measured (three autoplayed nights ×3 — en night 27, cs night 5, ru night 12 — 3000 frames
each at 1280×720 and 1920×1080, `SHIFTELLA_PROFILE`, M-series Mac): frames over 8 ms went
from 27 to 6 in all, the worst from 12–60 ms to 8–17 ms; a frame that rasterises new glyphs
costs 3–5 ms on average (was 4–6).

### Updating

When bumping macroquad, check whether its atlas uploads only what changed; if so drop
`vendor/macroquad` and its `[patch.crates-io]` line, otherwise re-copy the new version from
`~/.cargo/registry/src/*/macroquad-*` (drop the `[[example]]` / `[[test]]` tables from its
`Cargo.toml`) and re-apply `git log -p -- vendor/macroquad`.
