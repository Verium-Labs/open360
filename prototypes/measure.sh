#!/bin/sh
set -eu
cd "$(dirname "$0")"
clang -fobjc-arc -framework AppKit -framework ApplicationServices measure.m -o target/measure
if [ "$#" -eq 0 ]; then set -- iced wgpu slint egui appkit; fi
for mode in paused scene; do
    for app in "$@"; do
        echo "$app / $mode"
        ./target/release/open360-"$app" --bench "--$mode" &
        pid=$!
        sleep 2
        ./target/measure "$pid"
        wait "$pid"
    done
done
