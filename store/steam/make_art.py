"""Builds the Steam store and library images from real game renders.

Usage:
    python3 -I store/steam/make_art.py <raw dir> <out dir>

`<raw dir>` holds the renders this script crops (see store/steam/README.md for the commands):
  * art_train.png, art_quiet.png — `examples/store_art.rs` at 6400x3600 (the menu's street
    scene at 4x, with and without the night train),
  * <name>.png — in-game screenshots at 2880x1620 (`SHIFTELLA_SHOT`, window 1440x810 on a
    Retina screen), listed in SCREENSHOTS below.

Writes the capsules, library art, icons and 1920x1080 screenshots into `<out dir>`.
"""

import importlib.util
import os
import sys

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
FONT = os.path.join(ROOT, "assets", "fonts", "Inter-Bold.ttf")

# in-game screenshots, in store order: (raw name, store file name)
SCREENSHOTS = [
    ("storm_z", "01_snowed_in"),
    ("latte", "02_latte_art"),
    ("night_z", "03_busy_night"),
    ("walk_snow", "04_walk_home"),
    ("order", "05_order_card"),
    ("chai", "06_masala_chai"),
    ("build", "07_build"),
    ("app", "08_shiftella_app"),
    ("summary12", "09_morning_after"),
    ("jukebox", "10_jukebox"),
    ("book", "11_recipe_book"),
    ("backstep", "12_back_step"),
]

# wordmark colours, as in src/screens/menu/title.rs
LT, LB = (0xC7, 0xD2, 0xFE), (0x63, 0x66, 0xF1)
RT, RB = (0xDD, 0xD6, 0xFE), (0x7C, 0x3A, 0xED)
VIOLET = (0x7C, 0x3A, 0xED)
INDIGO = (0x63, 0x66, 0xF1)


def load_make_icon():
    sys.dont_write_bytecode = True  # no tools/__pycache__ left behind
    spec = importlib.util.spec_from_file_location(
        "make_icon", os.path.join(ROOT, "tools", "make_icon.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def smooth(t):
    return t * t * (3 - 2 * t)


def gradient(w, h):
    """The wordmark's 2D gradient: left→right indigo→violet, top→bottom light→deep."""
    small = Image.new("RGB", (64, 64))
    px = small.load()
    for y in range(64):
        fy = smooth(y / 63)
        for x in range(64):
            fx = x / 63
            top = [LT[i] + (RT[i] - LT[i]) * fx for i in range(3)]
            bot = [LB[i] + (RB[i] - LB[i]) * fx for i in range(3)]
            px[x, y] = tuple(int(top[i] + (bot[i] - top[i]) * fy) for i in range(3))
    return small.resize((w, h), Image.BICUBIC)


def wordmark(size):
    """'Shiftella' in Inter Bold (tracking -2 %) with the gradient; RGBA, tight box."""
    font = ImageFont.truetype(FONT, size)
    track = -size * 0.02
    widths = [font.getlength(ch) for ch in "Shiftella"]
    w = int(sum(widths) + track * 8 + size * 0.2)
    asc, desc = font.getmetrics()
    h = asc + desc
    mask = Image.new("L", (w, h), 0)
    d = ImageDraw.Draw(mask)
    x = size * 0.05
    for ch, cw in zip("Shiftella", widths):
        d.text((x, 0), ch, font=font, fill=255)
        x += cw + track
    box = mask.getbbox()
    mask = mask.crop(box)
    out = gradient(*mask.size).convert("RGBA")
    out.putalpha(mask)
    return out


def logo(height, mark_tile):
    """Brand mark + wordmark side by side, with soft shadow and violet glow; RGBA."""
    word = wordmark(int(height * 1.25))
    scale = height * 0.86 / word.height
    word = word.resize((int(word.width * scale), int(word.height * scale)), Image.LANCZOS)
    mark = mark_tile.resize((height, height), Image.LANCZOS)
    gap = int(height * 0.24)
    pad = int(height * 0.6)
    w = mark.width + gap + word.width + 2 * pad
    h = height + 2 * pad
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    content = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    content.alpha_composite(mark, (pad, pad))
    content.alpha_composite(word, (pad + mark.width + gap, pad + height - word.height - int(height * 0.04)))
    # violet haze behind, then a dark drop shadow, then the logo
    haze = Image.new("RGBA", (w, h), VIOLET + (0,))
    haze.putalpha(content.getchannel("A").point(lambda a: int(a * 0.55)))
    canvas.alpha_composite(haze.filter(ImageFilter.GaussianBlur(height * 0.28)))
    shadow = Image.new("RGBA", (w, h), (6, 3, 20, 0))
    shadow.putalpha(content.getchannel("A").point(lambda a: int(a * 0.7)))
    shadow = shadow.filter(ImageFilter.GaussianBlur(height * 0.05))
    canvas.alpha_composite(shadow, (0, int(height * 0.05)))
    canvas.alpha_composite(content)
    return canvas.crop(canvas.getbbox())


def crop_stage(img, x0, y0, x1, y1):
    """Crops a rect given in 1600x900 stage units from a render of any size."""
    k = img.width / 1600
    return img.crop((int(x0 * k), int(y0 * k), int(x1 * k), int(y1 * k)))


def darken_behind(img, box, strength=0.55):
    """A soft dark pool behind where the logo goes, so it reads at thumbnail size."""
    x0, y0, x1, y1 = box
    pool = Image.new("L", img.size, 0)
    ImageDraw.Draw(pool).ellipse(box, fill=int(255 * strength))
    pool = pool.filter(ImageFilter.GaussianBlur(max(x1 - x0, y1 - y0) * 0.18))
    dark = Image.new("RGBA", img.size, (8, 4, 24, 255))
    dark.putalpha(pool)
    out = img.convert("RGBA")
    out.alpha_composite(dark)
    return out


def place_logo(img, lg, cx, cy, width):
    """Puts the logo scaled to `width` px with its centre at (cx, cy) (fractions of img)."""
    s = width / lg.width
    lg = lg.resize((int(lg.width * s), int(lg.height * s)), Image.LANCZOS)
    x = int(img.width * cx - lg.width / 2)
    y = int(img.height * cy - lg.height / 2)
    img = darken_behind(img, (x - lg.width * 0.1, y - lg.height * 0.35,
                              x + lg.width * 1.1, y + lg.height * 1.35))
    img.alpha_composite(lg, (x, y))
    return img


def capsule(src, stage_box, size, logo_img=None, logo_at=None):
    img = crop_stage(src, *stage_box).convert("RGBA").resize(size, Image.LANCZOS)
    if logo_img is not None:
        cx, cy, wf = logo_at
        img = place_logo(img, logo_img, cx, cy, size[0] * wf)
    return img


def save(img, out, name, fmt="png"):
    path = os.path.join(out, name)
    if fmt == "jpg":
        img.convert("RGB").save(path, quality=92, optimize=True, progressive=True)
    else:
        img.save(path, optimize=True)
    print(f"{name}: {img.width}x{img.height}")


def main(argv):
    raw, out = argv[1], argv[2]
    os.makedirs(os.path.join(out, "screenshots"), exist_ok=True)
    mi = load_make_icon()
    tile = mi.tile_image()
    train = Image.open(os.path.join(raw, "art_train.png")).convert("RGB")
    quiet = Image.open(os.path.join(raw, "art_quiet.png")).convert("RGB")
    lg = logo(400, tile)

    # store capsules (game artwork + the game's name only)
    # (header and small: the quiet street, so the name has the sky to itself)
    save(capsule(quiet, (150, 120, 1600, 798), (920, 430), lg, (0.28, 0.21, 0.46)),
         out, "header_capsule_920x430.png")
    save(capsule(quiet, (200, 130, 1600, 657), (462, 174), lg, (0.5, 0.47, 0.8)),
         out, "small_capsule_462x174.png")
    save(capsule(train, (20, 0, 1590, 900), (1232, 706), lg, (0.24, 0.14, 0.40)),
         out, "main_capsule_1232x706.png")
    save(capsule(train, (540, 0, 1291, 900), (748, 896), lg, (0.47, 0.12, 0.82)),
         out, "vertical_capsule_748x896.png")
    save(capsule(quiet, (0, 0, 1600, 900), (1438, 810)).filter(ImageFilter.GaussianBlur(3)),
         out, "page_background_1438x810.png")

    # library
    save(capsule(train, (603, 0, 1203, 900), (600, 900), lg, (0.5, 0.13, 0.84)),
         out, "library_capsule_600x900.png")
    save(capsule(quiet, (150, 120, 1600, 798), (920, 430), lg, (0.28, 0.21, 0.46)),
         out, "library_header_920x430.png")
    save(capsule(train, (0, 236, 1600, 752), (3840, 1240)), out, "library_hero_3840x1240.png")
    lib_logo = lg.copy()
    s = min(1280 / lib_logo.width, 720 / lib_logo.height)
    lib_logo = lib_logo.resize((int(lib_logo.width * s), int(lib_logo.height * s)), Image.LANCZOS)
    save(lib_logo, out, "library_logo_transparent.png")

    # icons
    save(mi.icon_image().resize((256, 256), Image.LANCZOS), out, "shortcut_icon_256.png")
    app = Image.new("RGBA", (184, 184), (20, 12, 44, 255))
    app.alpha_composite(tile.resize((184, 184), Image.LANCZOS))
    save(app, out, "app_icon_184.jpg", "jpg")

    # screenshots: 2880x1620 → 1920x1080
    for raw_name, name in SCREENSHOTS:
        shot = Image.open(os.path.join(raw, raw_name + ".png")).convert("RGB")
        shot = shot.resize((1920, 1080), Image.LANCZOS)
        save(shot, os.path.join(out, "screenshots"), name + ".jpg", "jpg")


if __name__ == "__main__":
    main(sys.argv)
