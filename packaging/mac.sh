#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo build --release --locked
app="dist/Open 360.app"
mkdir -p "$app/Contents/MacOS"
mkdir -p "$app/Contents/Resources"
cp assets/Open360.icns "$app/Contents/Resources/"
cp packaging/Info.plist "$app/Contents/"
cp "${CARGO_TARGET_DIR:-target}/release/open360" "$app/Contents/MacOS/Open 360"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
