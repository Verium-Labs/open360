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
plist="$app/Contents/Info.plist"
version=$(cargo metadata --no-deps --format-version 1 --locked | plutil -extract packages.0.version raw -o - -)
plutil -insert CFBundleVersion -string "$(cat packaging/build-number)" "$plist"
plutil -insert CFBundleShortVersionString -string "${version%%-*}" "$plist"
if [ -n "${OPEN360_SDK:-}" ]; then
  channel=stable
  case "$version" in *-alpha.*) channel=alpha;; esac
  plutil -insert SUPublicEDKey -string "${OPEN360_MACOS_KEY:?}" "$plist"
  plutil -insert SUFeedURL -string "https://verium-labs.github.io/open360/updates/$channel/macos.xml" "$plist"
  plutil -insert SUScheduledCheckInterval -integer 86400 "$plist"
  plutil -insert SURequireFeedBundleIdentifier -bool YES "$plist"
  plutil -insert SURequireSignedFeed -bool YES "$plist"
  plutil -insert SUVerifyUpdateBeforeExtraction -bool YES "$plist"
  ditto "$OPEN360_SDK/Sparkle.framework" "$app/Contents/Frameworks/Sparkle.framework"
  cp "$OPEN360_SDK/LICENSE" "$app/Contents/Resources/Sparkle-LICENSE"
fi
codesign --force --sign - "$app"
codesign --verify --strict "$app"
