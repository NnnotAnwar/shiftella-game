//! Pixel diff of two screenshots (before / after a change that must not change the look).
//!
//!     cargo run --release --example png_diff -- a.png b.png [diff.png]
//!
//! Prints how many pixels differ, how many by more than 8/255 in some channel, and the
//! largest channel difference; `diff.png` shows the differences in red over a dimmed `a`.
//! Exit code 0 if identical, 1 if they differ, 2 on bad input.

use macroquad::texture::Image;

fn load(path: &str) -> Image {
    let bytes = std::fs::read(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        std::process::exit(2)
    });
    Image::from_file_with_format(&bytes, Some(macroquad::prelude::ImageFormat::Png)).unwrap_or_else(
        |e| {
            eprintln!("{path}: {e}");
            std::process::exit(2)
        },
    )
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: png_diff a.png b.png [diff.png]");
        std::process::exit(2);
    }
    let (a, b) = (load(&args[0]), load(&args[1]));
    if (a.width, a.height) != (b.width, b.height) {
        println!(
            "size differs: {}x{} vs {}x{}",
            a.width, a.height, b.width, b.height
        );
        std::process::exit(1);
    }
    let mut out = a.bytes.clone();
    let (mut diff, mut big, mut max) = (0usize, 0usize, 0u8);
    let w = a.width as usize;
    let mut bb = (usize::MAX, usize::MAX, 0usize, 0usize);
    for (i, (pa, pb)) in a
        .bytes
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.bytes.as_chunks::<4>().0)
        .enumerate()
    {
        let d = (0..3).map(|c| pa[c].abs_diff(pb[c])).max().unwrap_or(0);
        let o = &mut out[i * 4..i * 4 + 4];
        for c in o.iter_mut().take(3) {
            *c /= 3;
        }
        o[3] = 255;
        if d > 0 {
            let (x, y) = (i % w, i / w);
            bb = (bb.0.min(x), bb.1.min(y), bb.2.max(x), bb.3.max(y));
            diff += 1;
            max = max.max(d);
            if d > 8 {
                big += 1;
            }
            o[0] = d.saturating_mul(8).saturating_add(80);
        }
    }
    let n = (a.width as usize * a.height as usize).max(1);
    print!(
        "{diff} px differ ({:.3} %), {big} by > 8, max {max}",
        diff as f64 * 100.0 / n as f64
    );
    if diff > 0 {
        print!(", within x {}..{} y {}..{}", bb.0, bb.2, bb.1, bb.3);
    }
    println!();
    if let Some(p) = args.get(2) {
        // (`export_png` writes the rows bottom-up, as GL reads them: flip them first)
        let row = w * 4;
        let out: Vec<u8> = out.chunks(row).rev().flatten().copied().collect();
        Image {
            bytes: out,
            width: a.width,
            height: a.height,
        }
        .export_png(p);
    }
    std::process::exit(if diff == 0 { 0 } else { 1 });
}
