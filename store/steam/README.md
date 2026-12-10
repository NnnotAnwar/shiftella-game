# Steam store assets

Everything for the Steam store page and library, made from the game's own renders: no mock-ups and
no drawn-over art. The text is in [store-page.md](store-page.md).

## Files (`images/`)

| Steamworks slot | File | Size |
|---|---|---|
| Header capsule | `header_capsule_920x430.png` | 920×430 |
| Small capsule | `small_capsule_462x174.png` | 462×174 |
| Main capsule | `main_capsule_1232x706.png` | 1232×706 |
| Vertical capsule | `vertical_capsule_748x896.png` | 748×896 |
| Page background (optional) | `page_background_1438x810.png` | 1438×810 |
| Library capsule | `library_capsule_600x900.png` | 600×900 |
| Library header | `library_header_920x430.png` | 920×430 |
| Library hero (no text) | `library_hero_3840x1240.png` | 3840×1240 |
| Library logo (transparent) | `library_logo_transparent.png` | 1280 wide |
| Shortcut icon | `shortcut_icon_256.png` | 256×256 |
| App icon | `app_icon_184.jpg` | 184×184 |
| Screenshots (12, in store order) | `screenshots/01_…12_….jpg` | 1920×1080 |

Capsule rules this follows: only the game's artwork and its name. No review quotes, awards,
discounts or "wishlist now". The hero has no logo or title; the café's own signs in the scene
(CAFÉ NOCTURNE, HOLEŠOVICE, OPEN) are part of the scene. If Steam's review objects to them,
crop the hero lower.

Still missing: a **trailer**. It's optional but strongly recommended. Record it from real
gameplay; `SHIFTELLA_SHOT_EVERY` saves frames for ffmpeg.

## How to regenerate

All of it runs hidden: no window is shown and no focus is taken. Run it from the main checkout,
which has `assets/audio`. Audio isn't needed for the renders, though.

```bash
cargo build --release && cargo build --release --example store_art
RAW=/tmp/steam-raw; OUT=store/steam/images; mkdir -p $RAW

# the street scene, menu-free, at 6400x3600 (with and without the night train)
SHIFTELLA_T=9.5 SHIFTELLA_SHOT=$RAW/art_train.png ./target/release/examples/store_art
SHIFTELLA_T=30  SHIFTELLA_SHOT=$RAW/art_quiet.png ./target/release/examples/store_art

# screenshots: a 1440x810 window on a Retina screen saves 2880x1620
shot() { n=$1; shift; env SHIFTELLA_HIDDEN=1 SHIFTELLA_WINDOW=1440x810 SHIFTELLA_LANG=en \
  SHIFTELLA_SETTINGS=$RAW/settings.ron SHIFTELLA_SAVES=$RAW/saves "$@" \
  SHIFTELLA_SHOT=$RAW/$n.png ./target/release/shiftella-game; }
shot storm_z   SHIFTELLA_SCENE=storm SHIFTELLA_ZOOM=1.6
shot latte     SHIFTELLA_SCENE=minigame SHIFTELLA_MG=latte SHIFTELLA_MG_T=6
shot night_z   SHIFTELLA_SCENE=night SHIFTELLA_NIGHT=12 SHIFTELLA_TIME=00:40 SHIFTELLA_ZOOM=1.5
shot walk_snow SHIFTELLA_SCENE=walk_home_snow
shot order     SHIFTELLA_SCENE=order_card
shot chai      SHIFTELLA_SCENE=minigame SHIFTELLA_MG=chai SHIFTELLA_MG_T=8
shot build     SHIFTELLA_SCENE=build
shot app       SHIFTELLA_SCENE=app
shot summary12 SHIFTELLA_SCENE=cat SHIFTELLA_CAT=6
shot jukebox   SHIFTELLA_SCENE=jukebox
shot book      SHIFTELLA_SCENE=book
shot backstep  SHIFTELLA_SCENE=backstep

python3 -I store/steam/make_art.py $RAW $OUT
```

`make_art.py` crops and scales the renders and draws the logo: the brand mark from
`tools/make_icon.py` and the wordmark in Inter Bold, with the gradient the main menu uses
(`src/screens/menu/title.rs`).

For screenshots on the Czech, Russian or Ukrainian page, run the same shots with
`SHIFTELLA_LANG=cs|ru|uk`. Then upload them with Steam's language suffix (e.g. `01_snowed_in_czech.jpg`).
