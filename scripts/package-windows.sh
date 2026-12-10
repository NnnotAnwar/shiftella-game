#!/bin/sh
# Builds dist/Shiftella-windows/ and dist/Shiftella-windows.zip from a Windows executable.
#
#   ./scripts/package-windows.sh <path/to/shiftella-game.exe>          # the release build
#   ./scripts/package-windows.sh --dev <path/to/shiftella-game.exe>    # the developer build
#
# The executable is built elsewhere: on a Windows machine / CI runner
# (`cargo build --release --target x86_64-pc-windows-msvc`), or cross-compiled here
# (`--target x86_64-pc-windows-gnu`). This script only lays the folder out: the game
# finds `assets/` next to the .exe (src/main.rs `find_assets`), so the layout is flat:
#
#   Shiftella/
#     Shiftella.exe
#     assets/{audio,data,fonts,i18n,icon}
#     OFL-Inter.txt
#
# As on macOS, the generated (ElevenLabs) audio is not in git; it is bundled only if present
# locally. The CC0 sounds are always bundled.
set -eu

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"

NAME="Shiftella"
ZIP="dist/Shiftella-windows.zip"
EXE=""
for arg in "$@"; do
    case "$arg" in
        --dev)
            NAME="Shiftella Dev"
            ZIP="dist/Shiftella-Dev-windows.zip"
            ;;
        *) EXE="$arg" ;;
    esac
done
if [ -z "$EXE" ] || [ ! -f "$EXE" ]; then
    echo "usage: $0 [--dev] <path/to/shiftella-game.exe>" >&2
    exit 2
fi

# Make sure the generated translations are up to date
cargo run --release --quiet --example content_i18n_build >/dev/null

DIR="dist/$NAME"
echo "→ folder $DIR"
rm -rf "$DIR"
mkdir -p "$DIR/assets"
cp "$EXE" "$DIR/$NAME.exe"
for d in audio data fonts i18n icon; do
    # -L: a symlinked folder (the generated audio linked in from another checkout) is copied
    [ -d "assets/$d" ] && cp -RL "assets/$d" "$DIR/assets/$d"
done
cp assets/fonts/OFL.txt "$DIR/OFL-Inter.txt"

echo "→ zip"
rm -f "$ZIP"
(cd dist && zip -qr "$(basename "$ZIP")" "$NAME")

du -sh "$DIR" "$ZIP"
echo "done: $DIR"
