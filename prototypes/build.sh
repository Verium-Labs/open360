#!/bin/sh
set -eu
cd "$(dirname "$0")"
cargo +1.100.1 build --release --locked -p open360-iced --no-default-features --features gpu
cp target/release/open360-iced target/release/open360-wgpu
cargo +1.100.1 build --release --locked -p open360-iced
cargo +1.100.1 build --release --locked -p open360-slint
cargo +1.100.1 build --release --locked -p open360-egui
if [ "$(uname)" = Darwin ]; then sh appkit/build.sh; fi
