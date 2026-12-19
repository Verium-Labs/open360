#!/bin/sh
set -eu
cd "$(dirname "$0")"
mkdir -p ../target/release
rustc +1.100.1 --edition 2024 --crate-type staticlib -C opt-level=s -C panic=abort bridge.rs -o ../target/libscene.a
clang -Os -Wall -fobjc-arc -framework AppKit -framework QuartzCore main.m ../target/libscene.a \
  -Wl,-dead_strip -o ../target/release/open360-appkit
strip -x ../target/release/open360-appkit
codesign --force --sign - ../target/release/open360-appkit
