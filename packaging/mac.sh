#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
if ! command -v cargo >/dev/null 2>&1 && [ -f "$HOME/.cargo/env" ]; then
  . "$HOME/.cargo/env"
fi
cargo build --release --locked
app="dist/Open360 Link.app"
mkdir -p "$app/Contents/MacOS"
mkdir -p "$app/Contents/Resources"
cp assets/Open360.icns "$app/Contents/Resources/"
cp packaging/Info.plist "$app/Contents/"
cp "${CARGO_TARGET_DIR:-target}/release/open360" "$app/Contents/MacOS/Open360 Link"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
